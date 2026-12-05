//! BL1425: Archive window empty state must have icon + one sentence + one action button.
//! Render test asserts all three elements produce visible pixels in the output.

use super::*;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

/// Pack an RGB triplet into a u32 pixel (RGBA layout, alpha=255).
fn rgb_to_u32(rgb: [u8; 3]) -> u32 {
    ((rgb[0] as u32) << 16) | ((rgb[1] as u32) << 8) | (rgb[2] as u32) | 0xFF000000
}

/// BL1425: the archive empty state renders an icon, a sentence and an action
/// button. Each produces non-background pixels so the user sees a deliberate
/// composition rather than a blank canvas.
#[test]
fn bl1425_archive_empty_state_has_icon_sentence_and_action_button() {
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let bg = rgb_to_u32(theme.panel);
    // Use a pane tall enough for the full layout (icon + title + button).
    let (w, h) = (400u32, 300u32);
    let mut buf = Renderer::new(w, h);
    buf.clear(theme.panel);

    // Draw the archive empty state (icon + sentence).
    draw_empty_archive(&mut buf, &theme, &mut font, 0, 0, w, h);
    // Draw the action button ("Open containing folder").
    draw_empty_action(
        &mut buf, &theme, &mut font, 0, 0, w, h,
        "Open containing folder", crate::controls::Act::ArchiveParent,
    );

    let pixels = buf.pixels();

    // Count pixels that differ from the background colour.
    let non_bg = pixels.iter().filter(|&&p| p != bg).count();

    assert!(
        non_bg > 100,
        "BL1425: archive empty state must render visible content (got {} non-bg pixels)", non_bg
    );

    // The icon region is in the upper-centre of the pane (roughly y=100..160).
    let row_px = w as usize;
    let icon_band = &pixels[100 * row_px..160 * row_px];
    let icon_pixels = icon_band.iter().filter(|&&p| p != bg).count();
    assert!(
        icon_pixels > 20,
        "BL1425: icon region must contain visible pixels (got {} in icon band)", icon_pixels
    );

    // The sentence ("This archive is empty.") is rendered below the icon.
    let title_band = &pixels[160 * row_px..200 * row_px];
    let title_pixels = title_band.iter().filter(|&&p| p != bg).count();
    assert!(
        title_pixels > 10,
        "BL1425: sentence region must contain visible text pixels (got {} in title band)", title_pixels
    );

    // The action button is in the lower portion of the pane (y=200..280).
    let button_band = &pixels[200 * row_px..280 * row_px];
    let button_pixels = button_band.iter().filter(|&&p| p != bg).count();
    assert!(
        button_pixels > 30,
        "BL1425: action button region must contain visible pixels (got {} in button band)", button_pixels
    );
}