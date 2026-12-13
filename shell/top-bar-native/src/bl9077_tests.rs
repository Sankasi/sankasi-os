//! BL9077: the user menu account header is a glass capsule that transmits the backdrop colour,
//! with a 1 px luminous perimeter rim (text_primary × 0.10 α) and no stray white line above it.
use super::*;
use crate::popover_data as pd;
use sankasi_ui::theme::Theme;
use tiny_skia::Pixmap;

const SCALES: [f32; 2] = [1.0, 1.5];
const BACKDROP: [u8; 3] = [128, 128, 128];

fn backdrop_pm(w: f32, h: f32, scale: f32) -> Pixmap {
    let mut pm = Pixmap::new((w * scale).ceil() as u32, (h * scale).ceil() as u32).unwrap();
    pm.fill(tiny_skia::Color::from_rgba8(BACKDROP[0], BACKDROP[1], BACKDROP[2], 255));
    pm
}

fn luma(pm: &Pixmap, x: f32, y: f32, scale: f32) -> f32 {
    let p = pm.pixel((x * scale) as u32, (y * scale) as u32).unwrap().demultiply();
    0.2126 * p.red() as f32 + 0.7152 * p.green() as f32 + 0.0722 * p.blue() as f32
}

/// BL9077: the account header card transmits the backdrop colour — its body luma stays above
/// half the backdrop's brightness in dark theme (not an opaque dark slab), and stays light in
/// light theme. The old popover_glass_card stacked SHELL_CARD_ALPHA on top of the popover tint,
/// producing a double-dark region that read as a solid header interrupting the glass material.
#[test]
fn bl9077_account_header_transmits_backdrop_not_opaque_dark() {
    for theme in [Theme::dark(), Theme::light()] {
        for scale in SCALES {
            let pw = 280.0f32;
            let ph = 240.0f32;
            let mut pm = backdrop_pm(pw, ph, scale);
            let mut text = crate::text::TextRenderer::new(13.0);
            user_menu::draw(&mut pm, &mut text, pw, "testuser", "Test User", None, None, &theme, "", scale, &[]);
            // Sample the account card body: inside the card, away from the rim and avatar.
            // Card starts at pd::PAD, pd::PAD and is USER_CARD_H tall.
            let sample_x = pd::PAD + pd::USER_CARD_INSET + pd::USER_AVATAR + 20.0;
            let sample_y = pd::PAD + pd::USER_CARD_H / 2.0;
            let l = luma(&pm, sample_x, sample_y, scale);
            if theme.dark {
                // Glass over mid-grey backdrop must keep at least half the backdrop brightness.
                // An opaque dark fill would drop below 40.
                assert!(l >= 50.0, "BL9077 dark: account card body luma {l:.0} must transmit backdrop (≥50), not be an opaque dark slab");
            } else {
                // Light theme: card body must stay light (above backdrop brightness).
                assert!(l >= 120.0, "BL9077 light: account card body luma {l:.0} must stay light (≥120)");
            }
        }
    }
}

/// BL9077: the account header has a 1 px uniform rim at text_primary × 0.10 α. No specular arc
/// (the stray white line above the header that the old popover_glass_card drew via ring_arc).
/// We verify by sampling pixels just inside the top edge of the card: none should be bright white
/// (luma > 200) which would indicate a specular highlight.
#[test]
fn bl9077_no_stray_white_line_above_account_header() {
    for theme in [Theme::dark(), Theme::light()] {
        for scale in SCALES {
            let pw = 280.0f32;
            let ph = 240.0f32;
            let mut pm = backdrop_pm(pw, ph, scale);
            let mut text = crate::text::TextRenderer::new(13.0);
            user_menu::draw(&mut pm, &mut text, pw, "testuser", "Test User", None, None, &theme, "", scale, &[]);
            // Scan the top 4 rows of pixels inside the account card for any bright white pixels
            // that would indicate a specular arc or stray white line.
            let card_top = pd::PAD;
            let card_left = pd::PAD + pd::USER_CARD_INSET;
            let card_right = pw - pd::PAD - pd::USER_CARD_INSET;
            let mut bright_count = 0u32;
            for dy in 1..=4u32 {
                let y = ((card_top + dy as f32) * scale) as u32;
                for dx in 0..((card_right - card_left) * scale) as u32 {
                    let x = (card_left * scale) as u32 + dx;
                    if let Some(p) = pm.pixel(x, y) {
                        let p = p.demultiply();
                        let l = 0.2126 * p.red() as f32 + 0.7152 * p.green() as f32 + 0.0722 * p.blue() as f32;
                        if l > 200.0 {
                            bright_count += 1;
                        }
                    }
                }
            }
            // Allow at most a handful of bright pixels from anti-aliased text or avatar edges,
            // but not a continuous white line (which would be dozens of pixels).
            assert!(bright_count < 10, "BL9077: found {bright_count} bright pixels in top 4 rows of account card — stray white line present");
        }
    }
}

/// BL9077: no opaque dark region taller than 4 px exists within the account card area.
/// An opaque dark fill would produce a contiguous band of low-luma pixels spanning the card height.
#[test]
fn bl9077_no_opaque_dark_region_taller_than_4px() {
    for theme in [Theme::dark(), Theme::light()] {
        for scale in SCALES {
            let pw = 280.0f32;
            let ph = 240.0f32;
            let mut pm = backdrop_pm(pw, ph, scale);
            let mut text = crate::text::TextRenderer::new(13.0);
            user_menu::draw(&mut pm, &mut text, pw, "testuser", "Test User", None, None, &theme, "", scale, &[]);
            // Scan vertically through the account card body (away from avatar and text) counting
            // consecutive dark rows. If any run exceeds 4 px, there's an opaque dark region.
            let sample_x = ((pd::PAD + pd::USER_CARD_INSET + pd::USER_AVATAR + 30.0) * scale) as u32;
            let card_top_px = (pd::PAD * scale) as u32;
            let card_bottom_px = ((pd::PAD + pd::USER_CARD_H) * scale) as u32;
            let dark_threshold = if theme.dark { 40.0 } else { 100.0 };
            let mut max_consecutive_dark = 0u32;
            let mut current_run = 0u32;
            for y in card_top_px..card_bottom_px {
                if let Some(p) = pm.pixel(sample_x, y) {
                    let p = p.demultiply();
                    let l = 0.2126 * p.red() as f32 + 0.7152 * p.green() as f32 + 0.0722 * p.blue() as f32;
                    if l < dark_threshold {
                        current_run += 1;
                    } else {
                        max_consecutive_dark = max_consecutive_dark.max(current_run);
                        current_run = 0;
                    }
                }
            }
            max_consecutive_dark = max_consecutive_dark.max(current_run);
            assert!(max_consecutive_dark <= 4, "BL9077: opaque dark region {max_consecutive_dark} px tall in account card (must be ≤4)");
        }
    }
}