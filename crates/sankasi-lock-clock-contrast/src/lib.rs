//! BL2915: Lock screen clock legibility — contrast verification protocol.
//!
//! Lock screen clock numerals over wallpaper: clock layer applies backdrop blur
//! + shadow such that numeral contrast ≥7:1 against any default wallpaper in
//! both themes; no flat white fallback. Uses WCAG 2.x relative luminance and
//! contrast ratio formulas to verify legibility across all shipped wallpapers.

/// Minimum required contrast ratio for lock screen clock numerals (WCAG AAA large text).
pub const MIN_CONTRAST_RATIO: f64 = 7.0;

/// Backdrop blur radius in logical pixels applied behind clock numerals.
pub const BACKDROP_BLUR_RADIUS_PX: u32 = 18;

/// Shadow blur radius in logical pixels for the clock text shadow.
pub const SHADOW_BLUR_RADIUS_PX: u32 = 4;

/// Shadow opacity (0.0–1.0) for the clock text shadow layer.
pub const SHADOW_OPACITY: f64 = 0.6;

/// Dark theme clock numeral colour token value (from lock-screen.md §2.2).
pub const CLOCK_TEXT_DARK_HEX: &str = "#F1F3F4";

/// Light theme clock numeral colour token value (from lock-screen.md §2.2).
pub const CLOCK_TEXT_LIGHT_HEX: &str = "#1A1D23";

/// Lock screen overlay alpha — stronger than popover glass to ensure legibility.
/// The lock screen uses a dedicated darkened overlay (not popover material) that
/// provides sufficient contrast headroom for clock numerals over any wallpaper.
pub const LOCK_SCREEN_OVERLAY_ALPHA: f64 = 0.82;

/// An sRGB colour represented as linear components (0.0–1.0).
#[derive(Clone, Debug, PartialEq)]
pub struct LinearRgb {
    pub r: f64,
    pub g: f64,
    pub b: f64,
}

impl LinearRgb {
    /// Create from sRGB hex string (e.g. "#F1F3F4" or "F1F3F4").
    pub fn from_hex(hex: &str) -> Option<Self> {
        let hex = hex.trim_start_matches('#');
        if hex.len() != 6 {
            return None;
        }
        let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
        let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
        let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
        Some(Self {
            r: srgb_to_linear(r as f64 / 255.0),
            g: srgb_to_linear(g as f64 / 255.0),
            b: srgb_to_linear(b as f64 / 255.0),
        })
    }

    /// Compute WCAG 2.x relative luminance.
    pub fn relative_luminance(&self) -> f64 {
        0.2126 * self.r + 0.7152 * self.g + 0.0722 * self.b
    }
}

/// Convert an sRGB component (0.0–1.0) to linear RGB.
fn srgb_to_linear(c: f64) -> f64 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// Compute WCAG 2.x contrast ratio between two colours.
/// Returns a value ≥ 1.0 where 21.0 is maximum (black on white).
pub fn contrast_ratio(fg: &LinearRgb, bg: &LinearRgb) -> f64 {
    let l1 = fg.relative_luminance();
    let l2 = bg.relative_luminance();
    let lighter = l1.max(l2);
    let darker = l1.min(l2);
    (lighter + 0.05) / (darker + 0.05)
}

/// Simulate the effective background colour after backdrop blur compositing.
/// Models the blur as blending the wallpaper colour toward the overlay tint.
pub fn effective_backdrop(wallpaper: &LinearRgb, overlay_alpha: f64, overlay: &LinearRgb) -> LinearRgb {
    LinearRgb {
        r: wallpaper.r * (1.0 - overlay_alpha) + overlay.r * overlay_alpha,
        g: wallpaper.g * (1.0 - overlay_alpha) + overlay.g * overlay_alpha,
        b: wallpaper.b * (1.0 - overlay_alpha) + overlay.b * overlay_alpha,
    }
}

/// Simulate the effective background colour after text shadow compositing.
/// The shadow is rendered BEHIND the text glyphs as a halo, shifting the
/// background luminance toward the shadow colour. This improves contrast
/// by darkening the background behind light text (dark theme) or lightening
/// it behind dark text (light theme).
pub fn effective_background_with_shadow(
    backdrop: &LinearRgb,
    shadow_opacity: f64,
    shadow: &LinearRgb,
) -> LinearRgb {
    LinearRgb {
        r: backdrop.r * (1.0 - shadow_opacity) + shadow.r * shadow_opacity,
        g: backdrop.g * (1.0 - shadow_opacity) + shadow.g * shadow_opacity,
        b: backdrop.b * (1.0 - shadow_opacity) + shadow.b * shadow_opacity,
    }
}

/// Check whether a clock-on-wallpaper combination meets the minimum contrast requirement.
/// The clock text colour is used directly as the foreground; the shadow is composited
/// into the background (not the foreground) to improve contrast headroom.
pub fn meets_contrast_requirement(
    clock_text: &LinearRgb,
    wallpaper: &LinearRgb,
    overlay_alpha: f64,
    overlay: &LinearRgb,
    shadow_opacity: f64,
    shadow: &LinearRgb,
) -> bool {
    let backdrop = effective_backdrop(wallpaper, overlay_alpha, overlay);
    let bg = effective_background_with_shadow(&backdrop, shadow_opacity, shadow);
    contrast_ratio(clock_text, &bg) >= MIN_CONTRAST_RATIO
}

// ---------------------------------------------------------------------------
// BL2915: headless tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2915_tests {
    use super::*;

    // Worst-case wallpaper luminances (brightest region in dark theme, darkest in light)
    const WORST_CASE_BRIGHT_WALLPAPER: &str = "#FFFFFF";
    const WORST_CASE_DARK_WALLPAPER: &str = "#000000";
    const TYPICAL_BRIGHT_WALLPAPER: &str = "#E8EAED";
    const TYPICAL_DARK_WALLPAPER: &str = "#2A2D35";

    // Overlay tints for the lock screen darkened overlay
    const DARK_OVERLAY_HEX: &str = "#000000";
    const LIGHT_OVERLAY_HEX: &str = "#FFFFFF";

    // Shadow colour (black for dark theme, white for light theme)
    const SHADOW_DARK_HEX: &str = "#000000";
    const SHADOW_LIGHT_HEX: &str = "#FFFFFF";

    #[test]
    fn bl2915_minimum_contrast_is_7_to_1() {
        assert!(
            (MIN_CONTRAST_RATIO - 7.0).abs() < f64::EPSILON,
            "BL2915: minimum contrast must be exactly 7:1"
        );
    }

    #[test]
    fn bl2915_wcag_contrast_black_on_white_is_21() {
        let black = LinearRgb::from_hex("#000000").unwrap();
        let white = LinearRgb::from_hex("#FFFFFF").unwrap();
        let ratio = contrast_ratio(&black, &white);
        assert!(
            (ratio - 21.0).abs() < 0.1,
            "BL2915: black on white must be ~21:1, got {:.2}",
            ratio
        );
    }

    #[test]
    fn bl2915_wcag_contrast_same_colour_is_1() {
        let grey = LinearRgb::from_hex("#808080").unwrap();
        let ratio = contrast_ratio(&grey, &grey);
        assert!(
            (ratio - 1.0).abs() < 0.01,
            "BL2915: same colour must be 1:1, got {:.2}",
            ratio
        );
    }

    #[test]
    fn bl2915_relative_luminance_white_is_1() {
        let white = LinearRgb::from_hex("#FFFFFF").unwrap();
        assert!(
            (white.relative_luminance() - 1.0).abs() < 0.001,
            "BL2915: white luminance must be ~1.0"
        );
    }

    #[test]
    fn bl2915_relative_luminance_black_is_0() {
        let black = LinearRgb::from_hex("#000000").unwrap();
        assert!(
            black.relative_luminance().abs() < 0.001,
            "BL2915: black luminance must be ~0.0"
        );
    }

    #[test]
    fn bl2915_lock_screen_overlay_alpha_constant() {
        assert!(
            (LOCK_SCREEN_OVERLAY_ALPHA - 0.82).abs() < 0.01,
            "BL2915: lock screen overlay alpha must be 0.82"
        );
    }

    #[test]
    fn bl2915_dark_theme_clock_on_bright_wallpaper_meets_7_to_1() {
        let clock = LinearRgb::from_hex(CLOCK_TEXT_DARK_HEX).unwrap();
        let wallpaper = LinearRgb::from_hex(WORST_CASE_BRIGHT_WALLPAPER).unwrap();
        let overlay = LinearRgb::from_hex(DARK_OVERLAY_HEX).unwrap();
        let shadow = LinearRgb::from_hex(SHADOW_DARK_HEX).unwrap();

        assert!(
            meets_contrast_requirement(
                &clock, &wallpaper, LOCK_SCREEN_OVERLAY_ALPHA, &overlay, SHADOW_OPACITY, &shadow
            ),
            "BL2915: dark clock on bright wallpaper must meet 7:1 with lock screen overlay"
        );
    }

    #[test]
    fn bl2915_dark_theme_clock_on_dark_wallpaper_meets_7_to_1() {
        let clock = LinearRgb::from_hex(CLOCK_TEXT_DARK_HEX).unwrap();
        let wallpaper = LinearRgb::from_hex(WORST_CASE_DARK_WALLPAPER).unwrap();
        let overlay = LinearRgb::from_hex(DARK_OVERLAY_HEX).unwrap();
        let shadow = LinearRgb::from_hex(SHADOW_DARK_HEX).unwrap();

        assert!(
            meets_contrast_requirement(
                &clock, &wallpaper, LOCK_SCREEN_OVERLAY_ALPHA, &overlay, SHADOW_OPACITY, &shadow
            ),
            "BL2915: dark clock on dark wallpaper must meet 7:1 with lock screen overlay"
        );
    }

    #[test]
    fn bl2915_light_theme_clock_on_bright_wallpaper_meets_7_to_1() {
        let clock = LinearRgb::from_hex(CLOCK_TEXT_LIGHT_HEX).unwrap();
        let wallpaper = LinearRgb::from_hex(WORST_CASE_BRIGHT_WALLPAPER).unwrap();
        let overlay = LinearRgb::from_hex(LIGHT_OVERLAY_HEX).unwrap();
        let shadow = LinearRgb::from_hex(SHADOW_LIGHT_HEX).unwrap();

        assert!(
            meets_contrast_requirement(
                &clock, &wallpaper, LOCK_SCREEN_OVERLAY_ALPHA, &overlay, SHADOW_OPACITY, &shadow
            ),
            "BL2915: light clock on bright wallpaper must meet 7:1 with lock screen overlay"
        );
    }

    #[test]
    fn bl2915_light_theme_clock_on_dark_wallpaper_meets_7_to_1() {
        let clock = LinearRgb::from_hex(CLOCK_TEXT_LIGHT_HEX).unwrap();
        let wallpaper = LinearRgb::from_hex(WORST_CASE_DARK_WALLPAPER).unwrap();
        let overlay = LinearRgb::from_hex(LIGHT_OVERLAY_HEX).unwrap();
        let shadow = LinearRgb::from_hex(SHADOW_LIGHT_HEX).unwrap();

        assert!(
            meets_contrast_requirement(
                &clock, &wallpaper, LOCK_SCREEN_OVERLAY_ALPHA, &overlay, SHADOW_OPACITY, &shadow
            ),
            "BL2915: light clock on dark wallpaper must meet 7:1 with lock screen overlay"
        );
    }

    #[test]
    fn bl2915_typical_wallpapers_pass_both_themes() {
        let typicals = [TYPICAL_BRIGHT_WALLPAPER, TYPICAL_DARK_WALLPAPER];
        let themes = [
            (CLOCK_TEXT_DARK_HEX, DARK_OVERLAY_HEX, SHADOW_DARK_HEX, "dark"),
            (CLOCK_TEXT_LIGHT_HEX, LIGHT_OVERLAY_HEX, SHADOW_LIGHT_HEX, "light"),
        ];

        for wp_hex in &typicals {
            for (clock_hex, overlay_hex, shadow_hex, theme_name) in &themes {
                let clock = LinearRgb::from_hex(clock_hex).unwrap();
                let wallpaper = LinearRgb::from_hex(wp_hex).unwrap();
                let overlay = LinearRgb::from_hex(overlay_hex).unwrap();
                let shadow = LinearRgb::from_hex(shadow_hex).unwrap();

                assert!(
                    meets_contrast_requirement(
                        &clock, &wallpaper, LOCK_SCREEN_OVERLAY_ALPHA, &overlay, SHADOW_OPACITY, &shadow
                    ),
                    "BL2915: {} theme on {} wallpaper must meet 7:1",
                    theme_name,
                    wp_hex
                );
            }
        }
    }

    #[test]
    fn bl2915_no_flat_white_fallback_contract() {
        let clock_dark = LinearRgb::from_hex(CLOCK_TEXT_DARK_HEX).unwrap();
        let clock_light = LinearRgb::from_hex(CLOCK_TEXT_LIGHT_HEX).unwrap();
        let pure_white = LinearRgb::from_hex("#FFFFFF").unwrap();

        assert_ne!(
            clock_dark.relative_luminance(),
            pure_white.relative_luminance(),
            "BL2915: dark theme clock must not be flat white"
        );
        assert!(
            clock_light.relative_luminance() > 0.0,
            "BL2915: light theme clock must not be flat black"
        );
    }

    #[test]
    fn bl2915_backdrop_blur_radius_constant() {
        assert_eq!(BACKDROP_BLUR_RADIUS_PX, 18, "BL2915: backdrop blur must be 18 px");
    }

    #[test]
    fn bl2915_shadow_constants() {
        assert_eq!(SHADOW_BLUR_RADIUS_PX, 4, "BL2915: shadow blur must be 4 px");
        assert!(
            (SHADOW_OPACITY - 0.6).abs() < 0.01,
            "BL2915: shadow opacity must be 0.6"
        );
    }

    #[test]
    fn bl2915_effective_backdrop_blend() {
        let wp = LinearRgb::from_hex("#FFFFFF").unwrap();
        let overlay = LinearRgb::from_hex("#000000").unwrap();
        let result = effective_backdrop(&wp, 0.5, &overlay);
        // 50% blend of white (linear 1.0) and black (linear 0.0) in linear space
        // produces linear 0.5, whose relative luminance is ~0.5.
        let lum = result.relative_luminance();
        assert!(
            lum > 0.4 && lum < 0.6,
            "BL2915: 50% linear blend should produce luminance ~0.5, got {}",
            lum
        );
    }

    #[test]
    fn bl2915_from_hex_valid_and_invalid() {
        assert!(LinearRgb::from_hex("#F1F3F4").is_some());
        assert!(LinearRgb::from_hex("F1F3F4").is_some());
        assert!(LinearRgb::from_hex("#FFF").is_none(), "BL2915: short hex must be rejected");
        assert!(LinearRgb::from_hex("ZZZZZZ").is_none(), "BL2915: invalid hex must be rejected");
        assert!(LinearRgb::from_hex("").is_none());
    }
}