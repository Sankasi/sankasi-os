/// BL1738: headless Store layout test asserting the footer shows one primary
/// status line by default, with the full breakdown behind a "Details" disclosure.
use super::*;
use crate::state::StoreState;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

fn rgb_at(buf: &Renderer, x: u32, y: u32) -> [u8; 3] {
    let w = buf.size().0 as usize;
    let px = buf.pixels()[y as usize * w + x as usize];
    [
        ((px >> 16) & 0xFF) as u8,
        ((px >> 8) & 0xFF) as u8,
        (px & 0xFF) as u8,
    ]
}

/// Count non-background pixels in a horizontal band of the footer region.
fn ink_in_band(buf: &Renderer, y_start: u32, y_end: u32, x_start: u32, x_end: u32, bg: [u8; 3]) -> u32 {
    let mut count = 0u32;
    for y in y_start..y_end.min(buf.size().1) {
        for x in x_start..x_end.min(buf.size().0) {
            if rgb_at(buf, x, y) != bg {
                count += 1;
            }
        }
    }
    count
}

#[test]
fn bl1738_footer_shows_primary_status_by_default() {
    let theme = Theme::dark();
    let state = StoreState::new_for_test();
    let mut font = FontCache::new(13.0);
    let (w, h) = (1200u32, 800u32);
    let mut buf = Renderer::new(w, h);
    draw_frame(&mut buf, &theme, &mut font, &state);

    // The status bar is the bottom 28 px. The primary status line is drawn
    // at baseline y = h - 28 + 19 = h - 9. Scan the left portion (x=16..300)
    // of that row for text ink — this is where the primary count appears.
    let bar_top = h - 28;
    let primary_y_start = bar_top + 4;
    let primary_y_end = bar_top + 24;
    let primary_ink = ink_in_band(&buf, primary_y_start, primary_y_end, 16, 300, theme.bg);
    assert!(
        primary_ink > 20,
        "BL1738: footer must show primary status text in default state \
         (found {} ink pixels)",
        primary_ink
    );
}

// BL1959 removed the Details disclosure and the source breakdown from the footer (it keeps the app count and the catalogue date only):
// the tests of the collapsed disclosure, its label, the fitted primary status and the details text went with them.
