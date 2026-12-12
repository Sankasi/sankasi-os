/// BL1429: light theme top bar must use title_bar token #F6F7F9.
/// Headless colour-sample test renders the native top bar in light mode
/// with reduce_transparency (opaque) and asserts every interior pixel
/// matches the expected title_bar colour, confirming the token binding.
use super::*;
use sankasi_ui::theme::Theme;

#[test]
fn bl1429_light_theme_top_bar_uses_title_bar_f6f7f9() {
    let mut theme = Theme::light();
    theme.reduce_transparency = true;

    // Render the bar material at multiple scales to catch any
    // scale-dependent colour path.
    for scale in [1.0f32, 1.25, 1.5, 2.0] {
        let pw = (320.0 * scale) as u32;
        let ph = (28.0 * scale) as u32;
        let mut frame = Pixmap::new(pw, ph).unwrap();
        draw_bar_material(&theme, false, &mut frame, 320.0, 28.0, scale);

        // Sample a grid of interior pixels, avoiding the 2px edge where
        // rounding or anti-aliasing could introduce sub-pixel blending.
        let margin = (2.0 * scale) as u32;
        for y in margin..ph - margin {
            for x in margin..pw - margin {
                // BL5286: the bar's lower corners are rounded (10 px radius), clear outside the arc
                if y as f32 >= ph as f32 - 10.0 * scale && ((x as f32) < 10.0 * scale || x as f32 >= pw as f32 - 10.0 * scale) { continue; }
                let p = frame.pixel(x, y).unwrap();
                assert_eq!(
                    [p.red(), p.green(), p.blue(), p.alpha()],
                    [0xF6, 0xF7, 0xF9, 255],
                    "BL1429: light bar pixel at ({x},{y}) scale={scale} must be \
                     title_bar #F6F7F9, got #{:02X}{:02X}{:02X} alpha={}",
                    p.red(), p.green(), p.blue(), p.alpha()
                );
            }
        }
    }
}

#[test]
fn bl1429_light_bar_inactive_also_uses_title_bar_f6f7f9() {
    let mut theme = Theme::light();
    theme.reduce_transparency = true;

    // Inactive monitor state must still bind to the same title_bar token.
    let scale = 1.5f32;
    let pw = (320.0 * scale) as u32;
    let ph = (28.0 * scale) as u32;
    let mut frame = Pixmap::new(pw, ph).unwrap();
    draw_bar_material(&theme, true, &mut frame, 320.0, 28.0, scale);

    let margin = (2.0 * scale) as u32;
    for y in margin..ph - margin {
        for x in margin..pw - margin {
            // BL5286: the bar's lower corners are rounded (10 px radius), clear outside the arc
            if y as f32 >= ph as f32 - 10.0 * scale && ((x as f32) < 10.0 * scale || x as f32 >= pw as f32 - 10.0 * scale) { continue; }
            let p = frame.pixel(x, y).unwrap();
            assert_eq!(
                [p.red(), p.green(), p.blue(), p.alpha()],
                [0xF6, 0xF7, 0xF9, 255],
                "BL1429: inactive light bar pixel at ({x},{y}) must be \
                 title_bar #F6F7F9, got #{:02X}{:02X}{:02X} alpha={}",
                p.red(), p.green(), p.blue(), p.alpha()
            );
        }
    }
}

#[test]
fn bl1429_light_bar_token_override_changes_colour_not_default() {
    // Verify the bar actually reads the title_bar token rather than
    // hardcoding #F6F7F9: override the token and confirm the new
    // colour appears in rendered pixels.
    let mut theme = Theme::light();
    theme.reduce_transparency = true;
    theme.x.insert("titlebar".into(), [0xAA, 0xBB, 0xCC]);

    let scale = 1.0f32;
    let pw = (320.0 * scale) as u32;
    let ph = (28.0 * scale) as u32;
    let mut frame = Pixmap::new(pw, ph).unwrap();
    draw_bar_material(&theme, false, &mut frame, 320.0, 28.0, scale);

    let cx = (160.0 * scale) as u32;
    let cy = (14.0 * scale) as u32;
    let p = frame.pixel(cx, cy).unwrap();
    assert_eq!(
        [p.red(), p.green(), p.blue()],
        [0xAA, 0xBB, 0xCC],
        "BL1429: overridden titlebar token must appear in rendered pixels, \
         got #{:02X}{:02X}{:02X}",
        p.red(), p.green(), p.blue()
    );
    // Confirm it is NOT the default #F6F7F9 when overridden.
    assert_ne!(
        [p.red(), p.green(), p.blue()],
        [0xF6, 0xF7, 0xF9],
        "BL1429: overridden bar must not show default #F6F7F9"
    );
}