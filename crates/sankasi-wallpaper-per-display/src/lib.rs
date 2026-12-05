//! BL2802: Per-display wallpaper assignment protocol.
//!
//! When multiple displays are connected, Settings → Wallpaper shows a display
//! selector; each display can have an independent wallpaper or share one.
//! Assigning a wallpaper to Display B does not affect Display A. Independent
//! assignment supports mixed-aspect-ratio setups (e.g. 16:9 + 21:9).

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Information about a connected display.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DisplayInfo {
    /// Output name as reported by the compositor (e.g. "HDMI-A-1", "DP-1").
    pub name: String,
    /// Physical width in pixels.
    pub width_px: u32,
    /// Physical height in pixels.
    pub height_px: u32,
}

impl DisplayInfo {
    /// Create a new display info entry.
    pub fn new(name: impl Into<String>, width_px: u32, height_px: u32) -> Self {
        Self {
            name: name.into(),
            width_px,
            height_px,
        }
    }

    /// The aspect ratio as a string (e.g. "16:9", "21:9", "4:3").
    pub fn aspect_ratio_label(&self) -> String {
        let g = gcd(self.width_px, self.height_px);
        let w = self.width_px / g;
        let h = self.height_px / g;
        format!("{}:{}", w, h)
    }
}

/// Greatest common divisor for aspect ratio simplification.
fn gcd(mut a: u32, mut b: u32) -> u32 {
    while b != 0 {
        let t = b;
        b = a % b;
        a = t;
    }
    a.max(1)
}

/// Per-display wallpaper assignment state.
///
/// Maps output names to wallpaper ids. Outputs not present in the map
/// use the global default wallpaper.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PerDisplayWallpapers {
    /// Output name → wallpaper id mapping.
    #[serde(default)]
    pub assignments: HashMap<String, String>,
}

impl PerDisplayWallpapers {
    /// Create an empty per-display assignment set.
    pub fn new() -> Self {
        Self::default()
    }

    /// Assign a wallpaper to a specific display.
    /// This does NOT affect any other display's assignment.
    pub fn assign(&mut self, output_name: &str, wallpaper_id: &str) {
        self.assignments.insert(output_name.to_string(), wallpaper_id.to_string());
    }

    /// Remove a per-display assignment, reverting that display to the global default.
    pub fn clear(&mut self, output_name: &str) {
        self.assignments.remove(output_name);
    }

    /// Get the wallpaper id assigned to a specific display, if any.
    /// Returns None when the display uses the global default.
    pub fn get(&self, output_name: &str) -> Option<&str> {
        self.assignments.get(output_name).map(|s| s.as_str())
    }

    /// Resolve the effective wallpaper for a display: per-display override
    /// if set, otherwise the provided global default.
    pub fn resolve<'a>(&'a self, output_name: &str, global_default: &'a str) -> &'a str {
        self.assignments
            .get(output_name)
            .map(|s| s.as_str())
            .unwrap_or(global_default)
    }

    /// Number of displays with explicit per-display assignments.
    pub fn count(&self) -> usize {
        self.assignments.len()
    }

    /// Whether a specific display has an explicit assignment.
    pub fn has_assignment(&self, output_name: &str) -> bool {
        self.assignments.contains_key(output_name)
    }
}

// ---------------------------------------------------------------------------
// BL2802: headless tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2802_tests {
    use super::*;

    #[test]
    fn bl2802_assign_to_display_b_does_not_affect_display_a() {
        let mut pdw = PerDisplayWallpapers::new();

        // Assign wallpaper to Display A (16:9)
        pdw.assign("HDMI-A-1", "aurora");
        assert_eq!(pdw.get("HDMI-A-1"), Some("aurora"));

        // Assign different wallpaper to Display B (21:9)
        pdw.assign("DP-1", "obsidian-dark");
        assert_eq!(pdw.get("DP-1"), Some("obsidian-dark"));

        // Display A must be unaffected by Display B's assignment
        assert_eq!(
            pdw.get("HDMI-A-1"),
            Some("aurora"),
            "BL2802: assigning to DP-1 must not change HDMI-A-1"
        );

        // Display B must have its own wallpaper
        assert_eq!(
            pdw.get("DP-1"),
            Some("obsidian-dark"),
            "BL2802: DP-1 must have obsidian-dark"
        );
    }

    #[test]
    fn bl2802_unassigned_display_uses_global_default() {
        let pdw = PerDisplayWallpapers::new();
        let global = "fluid-default-light";

        assert_eq!(
            pdw.resolve("eDP-1", global),
            global,
            "BL2802: unassigned display must use global default"
        );
        assert_eq!(pdw.get("eDP-1"), None);
    }

    #[test]
    fn bl2802_resolve_prefers_per_display_over_global() {
        let mut pdw = PerDisplayWallpapers::new();
        pdw.assign("HDMI-A-1", "custom-wallpaper");

        assert_eq!(
            pdw.resolve("HDMI-A-1", "fluid-default-light"),
            "custom-wallpaper",
            "BL2802: per-display assignment must override global default"
        );
    }

    #[test]
    fn bl2802_clear_reverts_to_global_default() {
        let mut pdw = PerDisplayWallpapers::new();
        pdw.assign("DP-1", "aurora");
        assert!(pdw.has_assignment("DP-1"));

        pdw.clear("DP-1");
        assert!(!pdw.has_assignment("DP-1"));
        assert_eq!(pdw.get("DP-1"), None);
        assert_eq!(
            pdw.resolve("DP-1", "fluid-default-dark"),
            "fluid-default-dark",
            "BL2802: cleared display must revert to global default"
        );
    }

    #[test]
    fn bl2802_mixed_aspect_ratio_displays() {
        let display_16x9 = DisplayInfo::new("HDMI-A-1", 1920, 1080);
        let display_21x9 = DisplayInfo::new("DP-1", 3440, 1440);

        assert_eq!(display_16x9.aspect_ratio_label(), "16:9", "BL2802: 1920×1080 = 16:9");
        assert_eq!(display_21x9.aspect_ratio_label(), "43:18", "BL2802: 3440×1440 aspect");

        // Both can have independent wallpapers
        let mut pdw = PerDisplayWallpapers::new();
        pdw.assign(&display_16x9.name, "wallpaper-16x9");
        pdw.assign(&display_21x9.name, "wallpaper-ultrawide");

        assert_ne!(
            pdw.get("HDMI-A-1"),
            pdw.get("DP-1"),
            "BL2802: mixed-aspect displays must support different wallpapers"
        );
    }

    #[test]
    fn bl2802_reassign_same_display_updates_in_place() {
        let mut pdw = PerDisplayWallpapers::new();
        pdw.assign("HDMI-A-1", "first-choice");
        assert_eq!(pdw.get("HDMI-A-1"), Some("first-choice"));

        // Reassign the same display to a different wallpaper
        pdw.assign("HDMI-A-1", "second-choice");
        assert_eq!(
            pdw.get("HDMI-A-1"),
            Some("second-choice"),
            "BL2802: reassignment must update in place"
        );
        assert_eq!(pdw.count(), 1, "BL2802: reassignment must not add extra entries");
    }

    #[test]
    fn bl2802_multiple_displays_independent() {
        let mut pdw = PerDisplayWallpapers::new();

        // Three displays with three different wallpapers
        pdw.assign("HDMI-A-1", "wall-a");
        pdw.assign("DP-1", "wall-b");
        pdw.assign("eDP-1", "wall-c");

        assert_eq!(pdw.count(), 3);
        assert_eq!(pdw.get("HDMI-A-1"), Some("wall-a"));
        assert_eq!(pdw.get("DP-1"), Some("wall-b"));
        assert_eq!(pdw.get("eDP-1"), Some("wall-c"));

        // Changing one must not affect others
        pdw.assign("DP-1", "wall-b-updated");
        assert_eq!(pdw.get("HDMI-A-1"), Some("wall-a"), "BL2802: HDMI-A-1 unchanged");
        assert_eq!(pdw.get("eDP-1"), Some("wall-c"), "BL2802: eDP-1 unchanged");
        assert_eq!(pdw.get("DP-1"), Some("wall-b-updated"));
    }

    #[test]
    fn bl2802_serialization_roundtrip() {
        let mut pdw = PerDisplayWallpapers::new();
        pdw.assign("HDMI-A-1", "aurora");
        pdw.assign("DP-1", "obsidian-dark");

        let json = serde_json::to_string(&pdw).expect("BL2802: serialization must succeed");
        let restored: PerDisplayWallpapers =
            serde_json::from_str(&json).expect("BL2802: deserialization must succeed");
        assert_eq!(pdw, restored, "BL2802: roundtrip must preserve assignments");
    }

    #[test]
    fn bl2802_empty_assignments_serializes_cleanly() {
        let pdw = PerDisplayWallpapers::new();
        let json = serde_json::to_string(&pdw).expect("BL2802: serialization must succeed");
        let restored: PerDisplayWallpapers =
            serde_json::from_str(&json).expect("BL2802: deserialization must succeed");
        assert_eq!(restored.count(), 0, "BL2802: empty assignments must deserialize as empty");
    }

    #[test]
    fn bl2802_display_info_aspect_ratios() {
        // Common display resolutions
        let cases = [
            ((1920, 1080), "16:9"),
            ((2560, 1440), "16:9"),
            ((3840, 2160), "16:9"),
            ((1920, 1200), "8:5"),
            ((2560, 1600), "8:5"),
            ((1024, 768), "4:3"),
            ((1280, 1024), "5:4"),
        ];
        for ((w, h), expected) in cases {
            let d = DisplayInfo::new("test", w, h);
            assert_eq!(
                d.aspect_ratio_label(),
                expected,
                "BL2802: {}×{} should be {}",
                w, h, expected
            );
        }
    }

    #[test]
    fn bl2802_compositor_render_contract() {
        // Verify the contract: compositor reads wallpaper_per_output from desktop.json
        // and renders the correct wallpaper per output.
        let mut pdw = PerDisplayWallpapers::new();
        pdw.assign("HDMI-A-1", "wallpaper-16x9");
        pdw.assign("DP-1", "wallpaper-21x9");

        // Simulate compositor resolution for each output
        let global_default = "fluid-default-dark";
        let hdmi_wall = pdw.resolve("HDMI-A-1", global_default);
        let dp_wall = pdw.resolve("DP-1", global_default);
        let edp_wall = pdw.resolve("eDP-1", global_default);

        assert_eq!(hdmi_wall, "wallpaper-16x9", "BL2802: HDMI-A-1 gets its assigned wallpaper");
        assert_eq!(dp_wall, "wallpaper-21x9", "BL2802: DP-1 gets its assigned wallpaper");
        assert_eq!(edp_wall, global_default, "BL2802: eDP-1 falls back to global default");

        // Each output renders independently
        assert_ne!(hdmi_wall, dp_wall, "BL2802: different outputs can have different wallpapers");
    }
}