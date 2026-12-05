//! BL3272 / BL3273: HiDPI laptop panels at 1.25x and 1.5x, on virtual (headless) renderers at the real panel sizes. Fractional scaling is the
//! compositor's: a client draws at the exact scale (a buffer of round(logical x scale) pixels, viewport destination in logical px), the
//! compositor shows it 1:1 (`shell::fractional_exact`); this measures the client side of that contract with the toolkit's own renderer.
//! Needs real hardware: how a physical 14 inch 2560 x 1440 panel looks (sharpness by eye, subpixel layout of the panel) and the compositor's
//! frame pacing at the scale change (the `light.settle` 200 ms transition is the compositor's, tested with its output tests).
use sankasi_toolkit::icons::{blit_icon, svg_icon};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::{draw_text_baseline, FontCache};

const WHITE: [u8; 3] = [255, 255, 255];
const BLACK: [u8; 3] = [0, 0, 0];

fn is_ink(p: u32) -> bool {
    (p & 0xff) < 128
}

/// The row just under the lowest ink of a line of capitals (their baseline), in physical pixels.
fn ink_bottom(buf: &Renderer) -> Option<i32> {
    let (w, h) = buf.size_px();
    (0..h as i32).rev().find(|&y| (0..w as i32).any(|x| is_ink(buf.pixels()[(y as u32 * w + x as u32) as usize]))).map(|y| y + 1)
}

#[test]
fn bl3272_text_baselines_sit_on_the_physical_pixel_grid_within_half_a_pixel_at_1_25x() {
    for baseline in [18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 30, 41] {
        let mut buf = Renderer::new_scaled_f(200, 60, 1.25);
        buf.clear(WHITE);
        let mut font = FontCache::new(13.0);
        draw_text_baseline(&mut buf, &mut font, 8, baseline, "HEHE", BLACK);
        let bottom = ink_bottom(&buf).expect("drawn");
        let want = baseline as f64 * 1.25;
        assert!((bottom as f64 - want).abs() <= 0.5, "baseline {baseline}: ink ends at row {bottom}, the grid says {want}");
        // and it is whole pixels: the baseline row is fully dark across a stem, not a smear over two rows (a blur would leave the row below it grey)
        let (w, _) = buf.size_px();
        let below = (0..w as i32).filter(|&x| buf.pixels()[((bottom as u32) * w + x as u32) as usize] & 0xff < 200).count();
        assert!(below <= 2, "baseline {baseline}: {below} px of ink bleed under the baseline");
    }
}

#[test]
fn bl3272_icons_are_an_even_number_of_physical_pixels_at_1_25x() {
    let svg = "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 24 24\"><rect x=\"2\" y=\"2\" width=\"20\" height=\"20\" fill=\"currentColor\"/></svg>";
    for logical in [16u32, 18, 20, 22, 24, 28, 32, 48] {
        let mut buf = Renderer::new_scaled_f(120, 120, 1.25);
        buf.clear(WHITE);
        let icon = svg_icon(svg, logical, 2, BLACK).unwrap();
        blit_icon(&mut buf, &icon, 20, 20);
        let (w, h) = buf.size_px();
        let (mut x0, mut x1, mut y0, mut y1) = (i32::MAX, i32::MIN, i32::MAX, i32::MIN);
        for y in 0..h as i32 {
            for x in 0..w as i32 {
                if is_ink(buf.pixels()[(y as u32 * w + x as u32) as usize]) {
                    x0 = x0.min(x);
                    x1 = x1.max(x);
                    y0 = y0.min(y);
                    y1 = y1.max(y);
                }
            }
        }
        // the square's drawn part is 20/24 of the icon; the icon's own box is what must be even
        let (bw, bh) = ((x1 - x0 + 1) as f64, (y1 - y0 + 1) as f64);
        let box_w = bw * 24.0 / 20.0;
        let want = (logical as f64 * 1.25 / 2.0).round() * 2.0;
        assert!((box_w - want).abs() <= 1.5 && (bh * 24.0 / 20.0 - want).abs() <= 1.5, "{logical}: drew about {box_w:.1} px, the even size is {want}");
    }
}

#[test]
fn bl3273_a_36_px_row_is_54_physical_px_and_a_44_px_touch_target_is_66_at_1_5x() {
    let buf = Renderer::new_scaled_f(1280, 720, 1.5);
    assert_eq!(buf.size_px(), (1920, 1080), "1280 x 720 logical on a 1920 x 1080 panel at 1.5x");
    for y0 in 0..80 {
        assert_eq!(buf.px(y0 + 36) - buf.px(y0), 54, "a toggle row (36) starting at logical y {y0}");
        assert!(buf.px(y0 + 44) - buf.px(y0) >= 66, "a touch target (44) starting at {y0}");
    }
    // at 1.25 the same rows are whole too (45 and 55 px)
    let b = Renderer::new_scaled_f(1280, 720, 1.25);
    assert_eq!(b.px(36), 45);
    assert!(b.px(44) >= 55);
    // the physical size of a drawn row: fill a 36 px row and measure it
    let mut buf = Renderer::new_scaled_f(200, 100, 1.5);
    buf.clear(WHITE);
    buf.fill_rect(10, 13, 100, 36, BLACK);
    let (w, h) = buf.size_px();
    let rows = (0..h as i32).filter(|&y| is_ink(buf.pixels()[(y as u32 * w + 40) as usize])).count();
    assert_eq!(rows, 54, "the drawn row is 54 physical px high");
}
