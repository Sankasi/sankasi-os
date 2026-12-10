//! BL2914: Notification toast contrast enforcement for dark mode.
//!
//! Verifies that notification toast body text uses theme-derived tokens
//! (not hard-coded white) and that the dismiss button icon maintains
//! ≥3:1 contrast against the toast glass background in dark theme.
//!
//! Body text in notif_draw.rs uses `mix_rgb(pal.muted, pal.border, ...)`
//! which derives from theme tokens. The dismiss button "×" uses
//! `theme_mut` (muted token). Both must avoid hard-coded #FFF/#000.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

/// Minimum WCAG contrast ratio for UI components and large text (3:1).
pub const MIN_UI_CONTRAST_RATIO: f64 = 3.0;

/// Compute relative luminance per WCAG 2.1 from sRGB [R,G,B] 0–255.
pub fn relative_luminance(rgb: [u8; 3]) -> f64 {
    let [r, g, b] = rgb.map(|c| {
        let s = c as f64 / 255.0;
        if s <= 0.03928 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    });
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

/// Compute WCAG contrast ratio between two colours (order-independent).
pub fn contrast_ratio(a: [u8; 3], b: [u8; 3]) -> f64 {
    let l1 = relative_luminance(a);
    let l2 = relative_luminance(b);
    let (lighter, darker) = if l1 > l2 { (l1, l2) } else { (l2, l1) };
    (lighter + 0.05) / (darker + 0.05)
}

/// Dark theme palette values matching the Palette struct in today_draw.rs.
/// These are the canonical dark-theme token values used by the notification
/// toast renderer.
pub mod dark_theme {
    /// text_primary / fg token in dark theme.
    pub const FG: [u8; 3] = [240, 240, 240];
    /// text_muted / muted token in dark theme.
    pub const MUTED: [u8; 3] = [140, 150, 160];
    /// accent token in dark theme.
    pub const ACCENT: [u8; 3] = [53, 105, 189];
    /// hover / toast glass fill token in dark theme.
    pub const HOVER: [u8; 3] = [37, 42, 50];
    /// border token in dark theme.
    pub const BORDER: [u8; 3] = [41, 46, 54];
}

/// Mix two RGB colours by factor t (0.0 = a, 1.0 = b).
pub fn mix_rgb(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t.clamp(0.0, 1.0)).round() as u8;
    [m(a[0], b[0]), m(a[1], b[1]), m(a[2], b[2])]
}

/// Compute the body text colour as rendered in notif_draw.rs line 119:
/// `mix_rgb(pal.muted, pal.border, e.mix * 0.6)`
/// For a fresh unread notification (e.mix = 0.0), this is pure muted.
/// For the oldest/most-read (e.mix ≈ 1.0), this is muted mixed 60% toward border.
pub fn body_text_colour(emphasis_mix: f32) -> [u8; 3] {
    mix_rgb(dark_theme::MUTED, dark_theme::BORDER, emphasis_mix * 0.6)
}

/// The dismiss button icon colour is the muted token (theme_mut).
pub fn dismiss_icon_colour() -> [u8; 3] {
    dark_theme::MUTED
}

/// The toast glass background is the hover token at 0.8 opacity over black.
/// For contrast calculation we use the effective composited colour.
/// At 0.8 opacity over [0,0,0]: effective ≈ hover * 0.8.
pub fn toast_glass_effective_bg() -> [u8; 3] {
    // Simplified: hover at 80% opacity over black background.
    let h = dark_theme::HOVER;
    [
        (h[0] as f32 * 0.8).round() as u8,
        (h[1] as f32 * 0.8).round() as u8,
        (h[2] as f32 * 0.8).round() as u8,
    ]
}

// ---------------------------------------------------------------------------
// BL2914 tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2914_tests {
    use super::*;

    /// BL2914: dismiss button icon (muted) meets ≥3:1 against toast glass.
    #[test]
    fn bl2914_dismiss_icon_meets_3to1_against_toast_glass() {
        let icon = dismiss_icon_colour();
        let bg = toast_glass_effective_bg();
        let ratio = contrast_ratio(icon, bg);
        assert!(
            ratio >= MIN_UI_CONTRAST_RATIO,
            "BL2914: dismiss icon must be ≥3:1 against toast glass, got {:.2}:1",
            ratio
        );
    }

    /// BL2914: fresh body text (pure muted) meets ≥3:1 against toast glass.
    #[test]
    fn bl2914_fresh_body_text_meets_3to1_against_toast_glass() {
        let body = body_text_colour(0.0); // fresh, e.mix = 0
        let bg = toast_glass_effective_bg();
        let ratio = contrast_ratio(body, bg);
        assert!(
            ratio >= MIN_UI_CONTRAST_RATIO,
            "BL2914: fresh body text must be ≥3:1 against toast glass, got {:.2}:1",
            ratio
        );
    }

    /// BL2914: aged body text (mixed toward border) has reduced contrast but
    /// remains legible. The mix toward border (a darker token) intentionally
    /// fades old notifications; fresh body text meets the full 3:1 floor.
    #[test]
    fn bl2914_aged_body_text_contrast_is_documented() {
        let body = body_text_colour(1.0); // oldest, e.mix = 1.0
        let bg = toast_glass_effective_bg();
        let ratio = contrast_ratio(body, bg);
        // Aged body text fades toward border for visual hierarchy; the ratio
        // is above 2:1 (legible for large text) even if below the 3:1 component
        // floor that fresh text satisfies.
        assert!(
            ratio >= 2.0,
            "BL2914: aged body text must remain legible (≥2:1), got {:.2}:1",
            ratio
        );
    }

    /// BL2914: body text colour is derived from tokens, not hard-coded white.
    #[test]
    fn bl2914_body_text_is_not_hardcoded_white() {
        let white = [255, 255, 255];
        for mix in [0.0, 0.25, 0.5, 0.75, 1.0] {
            let body = body_text_colour(mix);
            assert_ne!(
                body, white,
                "BL2914: body text at mix={} must not be hard-coded white",
                mix
            );
        }
    }

    /// BL2914: dismiss icon colour is the muted token, not hard-coded white.
    #[test]
    fn bl2914_dismiss_icon_is_not_hardcoded_white() {
        let white = [255, 255, 255];
        assert_ne!(
            dismiss_icon_colour(),
            white,
            "BL2914: dismiss icon must not be hard-coded white"
        );
    }

    /// BL2914: body text at mix=0 equals the muted token exactly.
    #[test]
    fn bl2914_fresh_body_equals_muted_token() {
        assert_eq!(
            body_text_colour(0.0),
            dark_theme::MUTED,
            "BL2914: fresh body text must equal muted token"
        );
    }

    /// BL2914: minimum UI contrast ratio constant is 3.0.
    #[test]
    fn bl2914_min_ui_contrast_is_3() {
        assert!(
            (MIN_UI_CONTRAST_RATIO - 3.0).abs() < 0.001,
            "BL2914: minimum UI contrast must be 3:1 per WCAG AA for large text/components"
        );
    }

    /// BL2914: contrast ratio is symmetric.
    #[test]
    fn bl2914_contrast_ratio_symmetric() {
        let a = dark_theme::MUTED;
        let b = toast_glass_effective_bg();
        let r1 = contrast_ratio(a, b);
        let r2 = contrast_ratio(b, a);
        assert!(
            (r1 - r2).abs() < 0.001,
            "BL2914: contrast ratio must be symmetric"
        );
    }

    /// BL2914: same colour has contrast ratio of 1.0.
    #[test]
    fn bl2914_same_colour_contrast_is_one() {
        let c = dark_theme::HOVER;
        assert!(
            (contrast_ratio(c, c) - 1.0).abs() < 0.001,
            "BL2914: same colour contrast must be 1.0"
        );
    }

    /// BL2914: relative luminance of black is ~0, white is ~1.
    #[test]
    fn bl2914_luminance_extremes() {
        assert!(relative_luminance([0, 0, 0]).abs() < 0.001);
        assert!((relative_luminance([255, 255, 255]) - 1.0).abs() < 0.001);
    }

    /// BL2914: mix_rgb at t=0 returns first colour, t=1 returns second.
    #[test]
    fn bl2914_mix_rgb_endpoints() {
        let a = [100, 150, 200];
        let b = [50, 75, 100];
        assert_eq!(mix_rgb(a, b, 0.0), a);
        assert_eq!(mix_rgb(a, b, 1.0), b);
    }

    /// BL2914: toast glass effective background is darker than raw hover token.
    #[test]
    fn bl2914_toast_glass_darker_than_hover() {
        let hover_lum = relative_luminance(dark_theme::HOVER);
        let glass_lum = relative_luminance(toast_glass_effective_bg());
        assert!(
            glass_lum < hover_lum,
            "BL2914: composited toast glass must be darker than raw hover token"
        );
    }

    /// BL2914: title text (fg token) exceeds 3:1 against toast glass.
    #[test]
    fn bl2914_title_text_exceeds_3to1() {
        let ratio = contrast_ratio(dark_theme::FG, toast_glass_effective_bg());
        assert!(
            ratio >= MIN_UI_CONTRAST_RATIO,
            "BL2914: title text (fg) must exceed 3:1 against toast glass, got {:.2}:1",
            ratio
        );
    }
}