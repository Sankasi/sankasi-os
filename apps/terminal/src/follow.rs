//! BL10067 (astra1217/terminal-output-follow, P1): the explicit route back to live output.
//!
//! Reading older lines in the scrollback, the Terminal now says where the live output is and takes you
//! there: a 28 pt-high "New output ↓" button, inset 12 pt from the canvas's lower-right corner, its
//! label at 12 pt on a solid #F5F5F7 (Light) / #282828 (Dark) body. The lines being read stay put until
//! the button is activated — BL2210's hold, which BL10067 makes the shipped default — and activating it
//! returns to live output.
//!
//! The row fixes the height, the inset, the text size and the two solid fills. The width follows the
//! label so the arrow is never clipped, and the ink is the theme's own foreground, which BL9812 pins to
//! at least 7:1 on a solid body.

use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

/// The button's height: 28 pt (the row's spec).
pub const BUTTON_H: i32 = 28;
/// The inset from the canvas's lower-right corner, on both edges: 12 pt.
pub const INSET: i32 = 12;
/// The label's size: 12 pt.
pub const TEXT_PT: f32 = 12.0;
/// The label, with the down arrow the row names.
pub const LABEL: &str = "New output \u{2193}";
/// The padding either side of the label: the row fixes the height and the inset, not the width.
pub const PAD_X: i32 = 12;
/// The corner radius of the solid body.
pub const RADIUS: u32 = 6;

/// The solid body: #F5F5F7 in Light, #282828 in Dark (the same pair BL10069's preflight group uses).
pub fn fill(theme: &Theme) -> [u8; 3] {
    if theme.dark {
        [0x28, 0x28, 0x28]
    } else {
        [0xF5, 0xF5, 0xF7]
    }
}

/// The ink on the body: the theme's own foreground.
pub fn ink(theme: &Theme) -> [u8; 3] {
    theme.fg
}

/// The 12 pt label font. Built per call rather than cached: the design system reads its UI scale from
/// the font's role, so a cached one would go stale when the owner changes the scale.
pub fn label_font() -> FontCache {
    FontCache::new(TEXT_PT)
}

/// The button's rect (x, y, w, h) in a canvas `cw` × `ch` px: 28 px tall, 12 px in from the
/// lower-right corner, wide enough for the label. Drawing and the click test both go through here, so
/// the two can never disagree about where the button is.
pub fn rect(cw: u32, ch: u32) -> (i32, i32, i32, i32) {
    let font = label_font();
    let w = font.measure(LABEL).ceil() as i32 + PAD_X * 2;
    (cw as i32 - INSET - w, ch as i32 - INSET - BUTTON_H, w, BUTTON_H)
}

/// Paint the body and its label into `r`.
pub fn draw(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, r: (i32, i32, i32, i32)) {
    let (x, y, w, h) = r;
    buf.fill_rounded_rect(x, y, w as u32, h as u32, RADIUS, fill(theme));
    let tw = font.measure(LABEL).ceil() as i32;
    let baseline = sankasi_toolkit::text::baseline_for_row(font, y, h as u32);
    sankasi_toolkit::text::draw_text_baseline(buf, font, x + (w - tw) / 2, baseline, LABEL, ink(theme));
}

/// Whether a pointer at (`px`, `py`) is on the button.
pub fn hit(r: (i32, i32, i32, i32), px: f64, py: f64) -> bool {
    let (x, y, w, h) = r;
    px >= x as f64 && px < (x + w) as f64 && py >= y as f64 && py < (y + h) as f64
}

#[cfg(test)]
mod tests {
    use super::*;
    use sankasi_ui::theme::contrast;

    /// BL10067: the row's four numbers — 28 pt high, 12 pt in from the lower-right corner, 12 pt text,
    /// and the two solid fills — in both appearances.
    #[test]
    fn bl10067_the_button_is_28_pt_high_12_pt_in_with_the_spec_fills() {
        let (cw, ch) = (900u32, 600u32);
        for theme in [Theme::light(), Theme::dark()] {
            let (x, y, w, h) = rect(cw, ch);
            assert_eq!(h, BUTTON_H, "28 pt high");
            assert_eq!(BUTTON_H, 28);
            assert_eq!(INSET, 12);
            assert_eq!(cw as i32 - (x + w), INSET, "12 pt in from the right edge");
            assert_eq!(ch as i32 - (y + h), INSET, "12 pt in from the bottom edge");
            assert!(w > 0 && x > 0 && y > 0, "the button is inside the canvas: {x} {y} {w} {h}");
            // the label fits: the body is the label plus its padding on both sides
            let font = label_font();
            assert_eq!(font.size_px(), TEXT_PT, "12 pt text");
            let tw = font.measure(LABEL).ceil() as i32;
            assert_eq!(w, tw + PAD_X * 2, "the body is the label plus its padding");
            assert_eq!(fill(&theme), if theme.dark { [0x28, 0x28, 0x28] } else { [0xF5, 0xF5, 0xF7] });
            // the ink reads on the solid body
            let c = contrast(ink(&theme), fill(&theme));
            // lower case on purpose: tools/extract-strings.sh lifts every capitalised quoted literal out of
            // a file that is not named *_tests.rs, and this one is a test message, not a UI string.
            assert!(c >= 7.0, "{} ink on the button must be >= 7:1, got {c:.2}", if theme.dark { "dark" } else { "light" });
        }
    }

    /// BL10067: the click test agrees with the drawn rect, and only the button takes a click.
    #[test]
    fn bl10067_the_click_target_is_the_drawn_button() {
        let (cw, ch) = (900u32, 600u32);
        let r = rect(cw, ch);
        let (x, y, w, h) = r;
        assert!(hit(r, x as f64 + 1.0, y as f64 + 1.0), "the top-left corner is on it");
        assert!(hit(r, (x + w) as f64 - 1.0, (y + h) as f64 - 1.0), "the bottom-right corner is on it");
        assert!(!hit(r, (x + w) as f64, y as f64 + 1.0), "just past the right edge is not");
        assert!(!hit(r, x as f64 + 1.0, (y + h) as f64), "just below is not");
        assert!(!hit(r, x as f64 - 1.0, y as f64 + 1.0), "just left is not");
        // a canvas of any size keeps the same inset and height
        for (cw2, ch2) in [(320u32, 200), (1920, 1080), (400, 300)] {
            let (x2, y2, w2, h2) = rect(cw2, ch2);
            assert_eq!(h2, BUTTON_H);
            assert_eq!(cw2 as i32 - (x2 + w2), INSET);
            assert_eq!(ch2 as i32 - (y2 + h2), INSET);
        }
    }
}