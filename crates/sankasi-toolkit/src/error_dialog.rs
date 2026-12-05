//! BL3405: Error dialog material specification per depth-text-glass-rev1.md §2.1
//! and look-and-feel.md §7.
//!
//! Error dialogs use material.popover glass consistently: blur 18 px, saturation
//! 0.95, tint α 0.68 dark / 0.74 light, noise α 0.014 dark / 0.012 light;
//! radius xl (20 px); elevation e4.

use crate::render::{rgb_to_u32, u32_to_rgb, Renderer};
use crate::text::{draw_text_baseline, FontCache};
use sankasi_blur_behind::{
    BlurBehindRequest, BlurMaterial, BlurRegion, BLUR_RADIUS_PX, NOISE_ALPHA_DARK,
    NOISE_ALPHA_LIGHT, SATURATION, TINT_ALPHA_DARK, TINT_ALPHA_LIGHT,
};
use sankasi_ui::theme::Theme;

/// BL3405: error dialog corner radius in logical pixels (xl = 20 px per
/// look-and-feel.md §7). Matches design/tokens.json `dialog_radius`.
pub const ERROR_DIALOG_RADIUS: u32 = 20;

/// BL3405: error dialog elevation level (e4 = windows, dialogs and sheets per
/// design/tokens.json elevation note).
pub const ERROR_DIALOG_ELEVATION: u32 = 4;

/// BL3405: default error dialog width in logical pixels.
pub const ERROR_DIALOG_WIDTH: u32 = 360;

/// BL3405: default error dialog height in logical pixels.
pub const ERROR_DIALOG_HEIGHT: u32 = 180;

/// BL3405: padding inside the error dialog in logical pixels.
pub const ERROR_DIALOG_PADDING: u32 = 24;

/// BL3405: verify that error dialog material matches material.popover spec from
/// depth-text-glass-rev1.md §2.1. Returns the BlurMaterial for error dialogs.
pub fn error_dialog_material() -> BlurMaterial {
    BlurMaterial::popover()
}

/// BL3405: create a blur-behind request for an error dialog at the given screen
/// position and size. Uses material.popover glass parameters.
pub fn error_dialog_blur_request(x: i32, y: i32, w: u32, h: u32) -> BlurBehindRequest {
    BlurBehindRequest::popover(BlurRegion::new(x, y, w, h))
}

/// BL3405: draw an error dialog background with material.popover glass tint.
/// The compositor handles actual blur; this draws the tinted overlay that
/// represents the glass surface in headless rendering and tests.
pub fn draw_error_dialog_background(
    buf: &mut Renderer,
    theme: &Theme,
    x: i32,
    y: i32,
    w: u32,
    h: u32,
) {
    let dark = theme.dark;
    let tint_alpha = if dark { TINT_ALPHA_DARK } else { TINT_ALPHA_LIGHT };
    let tint_color = if dark { [20, 20, 25] } else { [240, 240, 245] };

    // Draw elevation shadow first (e4).
    crate::elevation::shadow(buf, theme, ERROR_DIALOG_ELEVATION, x, y, w as i32, h as i32, ERROR_DIALOG_RADIUS as f32, 1.0);

    // Draw tinted glass overlay with rounded corners.
    crate::glass::blend_rounded(buf, x, y, w, h, ERROR_DIALOG_RADIUS, tint_color, tint_alpha);

    // Draw subtle border.
    let border_color = theme.line;
    crate::controls::aa_round_rect_a(
        buf,
        x as f32,
        y as f32,
        w as f32,
        h as f32,
        ERROR_DIALOG_RADIUS as f32,
        border_color,
        0.5,
    );
}

/// BL3405: draw a complete error dialog with title, message, and dismiss button.
/// Returns the button rect for hit testing.
pub fn draw_error_dialog(
    buf: &mut Renderer,
    theme: &Theme,
    font: &mut FontCache,
    x: i32,
    y: i32,
    title: &str,
    message: &str,
) -> (i32, i32, i32, i32) {
    draw_error_dialog_background(buf, theme, x, y, ERROR_DIALOG_WIDTH, ERROR_DIALOG_HEIGHT);

    let pad = ERROR_DIALOG_PADDING as i32;
    let content_x = x + pad;
    let content_y = y + pad;
    let content_w = ERROR_DIALOG_WIDTH as i32 - pad * 2;

    // Title in error token colour.
    let error_color = theme.token("error").unwrap_or([200, 50, 50]);
    let asc = font.ascent().round() as i32;
    let lh = font.line_height().round() as i32;
    draw_text_baseline(buf, font, content_x, content_y + asc, title, error_color);

    // Message body.
    let fg = theme.fg;
    let lines = crate::glass::wrap_text(font, message, content_w as f32);
    let mut text_y = content_y + lh + 12;
    for line in &lines {
        draw_text_baseline(buf, font, content_x, text_y + asc, line, fg);
        text_y += lh + 4;
    }

    // Dismiss button at bottom-right.
    let btn_label = "OK";
    let btn_w = font.measure(btn_label).ceil() as i32 + 32;
    let btn_h: i32 = 32;
    let btn_x = x + ERROR_DIALOG_WIDTH as i32 - pad - btn_w;
    let btn_y = y + ERROR_DIALOG_HEIGHT as i32 - pad - btn_h;

    let accent = theme.accent;
    buf.fill_rounded_rect(btn_x, btn_y, btn_w as u32, btn_h as u32, 6, accent);
    draw_text_baseline(
        buf,
        font,
        btn_x + 16,
        btn_y + (btn_h - lh) / 2 + asc,
        btn_label,
        [255, 255, 255],
    );

    (btn_x, btn_y, btn_w, btn_h)
}

// ---------------------------------------------------------------------------
// BL3405 Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl3405_tests {
    use super::*;
    use sankasi_blur_behind::{
        BLUR_RADIUS_PX, NOISE_ALPHA_DARK, NOISE_ALPHA_LIGHT, SATURATION, TINT_ALPHA_DARK,
        TINT_ALPHA_LIGHT,
    };

    /// BL3405: error dialog uses material.popover blur radius (18 px).
    #[test]
    fn bl3405_error_dialog_blur_is_18px() {
        let m = error_dialog_material();
        assert_eq!(
            m.blur_radius_px, BLUR_RADIUS_PX,
            "BL3405: error dialog blur must be 18 px per material.popover"
        );
        assert_eq!(m.blur_radius_px, 18);
    }

    /// BL3405: error dialog uses material.popover saturation (0.95).
    #[test]
    fn bl3405_error_dialog_saturation_is_095() {
        let m = error_dialog_material();
        assert!(
            (m.saturation - SATURATION).abs() < f32::EPSILON,
            "BL3405: error dialog saturation must be 0.95"
        );
        assert!((m.saturation - 0.95).abs() < f32::EPSILON);
    }

    /// BL3405: error dialog tint alpha is 0.68 in dark theme.
    #[test]
    fn bl3405_error_dialog_tint_dark_is_068() {
        let m = error_dialog_material();
        assert!(
            (m.tint_alpha(true) - TINT_ALPHA_DARK).abs() < f32::EPSILON,
            "BL3405: dark tint must be 0.68"
        );
        assert!((m.tint_alpha(true) - 0.68).abs() < f32::EPSILON);
    }

    /// BL3405: error dialog tint alpha is 0.74 in light theme.
    #[test]
    fn bl3405_error_dialog_tint_light_is_074() {
        let m = error_dialog_material();
        assert!(
            (m.tint_alpha(false) - TINT_ALPHA_LIGHT).abs() < f32::EPSILON,
            "BL3405: light tint must be 0.74"
        );
        assert!((m.tint_alpha(false) - 0.74).abs() < f32::EPSILON);
    }

    /// BL3405: error dialog noise alpha is 0.014 in dark theme.
    #[test]
    fn bl3405_error_dialog_noise_dark_is_0014() {
        let m = error_dialog_material();
        assert!(
            (m.noise_alpha(true) - NOISE_ALPHA_DARK).abs() < f32::EPSILON,
            "BL3405: dark noise must be 0.014"
        );
        assert!((m.noise_alpha(true) - 0.014).abs() < f32::EPSILON);
    }

    /// BL3405: error dialog noise alpha is 0.012 in light theme.
    #[test]
    fn bl3405_error_dialog_noise_light_is_0012() {
        let m = error_dialog_material();
        assert!(
            (m.noise_alpha(false) - NOISE_ALPHA_LIGHT).abs() < f32::EPSILON,
            "BL3405: light noise must be 0.012"
        );
        assert!((m.noise_alpha(false) - 0.012).abs() < f32::EPSILON);
    }

    /// BL3405: error dialog radius is xl (20 px) per look-and-feel.md §7.
    #[test]
    fn bl3405_error_dialog_radius_is_xl_20px() {
        assert_eq!(
            ERROR_DIALOG_RADIUS, 20,
            "BL3405: error dialog radius must be xl (20 px)"
        );
    }

    /// BL3405: error dialog elevation is e4 (dialogs and sheets).
    #[test]
    fn bl3405_error_dialog_elevation_is_e4() {
        assert_eq!(
            ERROR_DIALOG_ELEVATION, 4,
            "BL3405: error dialog elevation must be e4"
        );
    }

    /// BL3405: blur request uses material.popover defaults.
    #[test]
    fn bl3405_blur_request_uses_popover_material() {
        let req = error_dialog_blur_request(100, 100, 360, 180);
        assert_eq!(req.material.blur_radius_px, 18);
        assert!((req.material.saturation - 0.95).abs() < f32::EPSILON);
        assert!((req.material.tint_alpha_dark - 0.68).abs() < f32::EPSILON);
        assert!((req.material.tint_alpha_light - 0.74).abs() < f32::EPSILON);
        assert!((req.material.noise_alpha_dark - 0.014).abs() < f32::EPSILON);
        assert!((req.material.noise_alpha_light - 0.012).abs() < f32::EPSILON);
        assert!(req.is_valid(), "BL3405: error dialog blur request must be valid");
    }

    /// BL3405: error dialog drawing does not panic with dark theme.
    #[test]
    fn bl3405_draw_error_dialog_dark_does_not_panic() {
        let theme = Theme::dark();
        let mut buf = Renderer::new(800, 600);
        let mut font = FontCache::new(14.0);
        let (bx, by, bw, bh) = draw_error_dialog(
            &mut buf,
            &theme,
            &mut font,
            220,
            210,
            "File Not Found",
            "The file 'missing.txt' could not be opened.",
        );
        assert!(bw > 0 && bh > 0, "BL3405: button must have positive size");
        assert!(bx >= 220 && by >= 210, "BL3405: button must be inside dialog");
    }

    /// BL3405: error dialog drawing does not panic with light theme.
    #[test]
    fn bl3405_draw_error_dialog_light_does_not_panic() {
        let theme = Theme::light();
        let mut buf = Renderer::new(800, 600);
        let mut font = FontCache::new(14.0);
        let (bx, by, bw, bh) = draw_error_dialog(
            &mut buf,
            &theme,
            &mut font,
            220,
            210,
            "Network Timeout",
            "Could not connect to the server.",
        );
        assert!(bw > 0 && bh > 0, "BL3405: button must have positive size");
        assert!(bx >= 220 && by >= 210, "BL3405: button must be inside dialog");
    }

    /// BL3405: error dialog background draws tinted overlay at correct position.
    #[test]
    fn bl3405_error_dialog_background_draws_pixels() {
        let theme = Theme::dark();
        let mut buf = Renderer::new(800, 600);
        let before = buf.pixels()[(300 * 800 + 300) as usize];
        draw_error_dialog_background(&mut buf, &theme, 200, 200, 360, 180);
        let after = buf.pixels()[(300 * 800 + 300) as usize];
        assert_ne!(
            before, after,
            "BL3405: dialog background must modify pixels inside dialog area"
        );
    }
}