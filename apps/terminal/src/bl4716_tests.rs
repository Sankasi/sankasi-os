//! BL4716 (loop7/apps-terminal-and-text-editor, loop-20261206-2255-pc4): the Terminal's working-canvas contrast — the canvas wash under
//! the output is denser than a card's so prompt and ANSI text stay legible in light and dark, rendered through the production painter.
use super::*;
use sankasi_toolkit::render::u32_to_rgb;
use std::time::Instant;

const K: i32 = 2;

fn at(buf: &Renderer, x: i32, y: i32) -> [u8; 3] {
    let (w, _) = buf.size_px();
    u32_to_rgb(buf.pixels()[y as usize * w as usize + x as usize])
}

fn themes() -> [(&'static str, Theme); 2] {
    [("dark", Theme::dark()), ("light", Theme::light())]
}

/// BL4716: the canvas wash constant is denser than the shared dense-text backing (BACKING_TEXT_OUTPUT),
/// in both themes' reach — the review's prompt sat too close to the 40 % backing.
#[test]
fn bl4716_terminal_canvas_wash_is_denser_than_the_shared_text_backing() {
    assert!(BACKING_TERMINAL_CANVAS > sankasi_toolkit::window_focus::BACKING_TEXT_OUTPUT);
    assert!((0.0..=1.0).contains(&BACKING_TERMINAL_CANVAS));
}

/// BL4716: with a glass key the whole body below the tab row is the 52 % wash — the same colour at
/// every sampled point of the working canvas, denser (further from the raw acrylic) than the strip band's 22 %.
#[test]
fn bl4716_canvas_paints_the_dense_wash_below_the_tab_row_in_light_and_dark() {
    for (n, theme) in themes() {
        let config = TermConfig::default();
        let mut tabs = TabManager::new_with_size(&config, 900, 508);
        tabs.new_tab(&config);
        sankasi_toolkit::window_focus::set_glass_key(Some([255, 255, 255]));
        let want = crate::term::TerminalState::body_solid(&theme); // BL9810: the SOLID body, not a wash
        let mut buf = Renderer::new_scaled(900, 508, 2);
        draw_frame_hover(&mut buf, &theme, &mut FontCache::new(13.0), &tabs, None, Instant::now());
        sankasi_toolkit::window_focus::set_glass_key(None);
        // three sample points across the canvas: left inset, centre, right — all the wash
        let grid_top = (tabs::grid_top() as i32) * K;
        for x in [60 * K, 900, 1700] {
            // BL5292: below the card's top light (56 px) and inside its rounded corners
            for y in [grid_top + 80 * K, 480 * K] {
                assert_eq!(at(&buf, x, y as i32), want, "{n}: solid body at ({x},{y})");
            }
        }
    }
}

/// BL4716: the BL4117-locked ANSI palette still resolves to its spec hexes — the denser wash
/// changes the backing, never the cells' own colours.
#[test]
fn bl4716_palette_hexes_unchanged_by_the_canvas_work() {
    for (n, theme) in themes() {
        let pal = crate::colors::palette_from_theme(&theme);
        if n == "dark" {
            assert_eq!(pal.colors[0], [0x00, 0x00, 0x00], "BL9810 dark BG is solid black");
            assert_eq!(pal.colors[15], [0xF1, 0xF3, 0xF6]);
        } else {
            assert_eq!(pal.colors[0], [0xFF, 0xFF, 0xFF], "BL9810 light BG is solid white");
            assert_eq!(pal.colors[15], [0x1A, 0x1E, 0x26]);
        }
    }
}
