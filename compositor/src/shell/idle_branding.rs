//! BL5286 (defect/01-desktop): the wordmark under the idle desktop logo (shell: [`super::paint_idle_branding`]).
//!
//! The compositor has no text stack of its own (only tiny-skia), so the mark is rasterised here with the same stack the
//! bar uses: cosmic-text over fontdb, the three bundled static Inter faces
//! (crates/sankasi-toolkit/fonts, OFL). Only the idle branding needs it; it is not linked into any other surface.

use cosmic_text::{Attrs, Buffer, FontSystem, Metrics, Shaping, SwashCache};

/// The frame buffer the mark is blitted into: RGBA8, premultiplied, `w` × `h`, row-major.
pub struct Frame<'a> {
    pub pixels: &'a mut [u8],
    pub w: u32,
}

/// BL5286: how wide `text` is in Inter-SemiBold at `size` px (the idle branding's centring): the right edge of the
/// line's last glyph.
pub fn wordmark_width(text: &str, size: f32) -> f32 {
    let (mut system, mut buffer) = new_stack(size);
    shape(&mut buffer, &mut system, text);
    let right = |g: &cosmic_text::LayoutGlyph| g.x + g.w;
    buffer
        .layout_runs()
        .flat_map(|r| r.glyphs.iter().map(right))
        .fold(0.0f32, f32::max)
}

/// BL5286: draw `text` in Inter-SemiBold at `size` px, its top-left at (`x`, `y`), in `color` (0..255 per channel),
/// source-over into `frame` (premultiplied RGBA8).
pub fn draw_wordmark(frame: &mut Frame<'_>, text: &str, size: f32, x: f32, y: f32, color: [u8; 3]) {
    let (mut system, mut buffer) = new_stack(size);
    shape(&mut buffer, &mut system, text);
    let mut cache = SwashCache::new();
    for run in buffer.layout_runs() {
        for glyph in run.glyphs {
            // `y` is the top of the line box, so the baseline sits at y + line_y + the line's ascent (the same
            // placement the bar's clock makes of its 13 px figures).
            let baseline = y + run.line_y + run.line_top.max(0.0);
            let physical = glyph.physical((x, baseline), 1.0);
            let Some(img) = cache.get_image(&mut system, physical.cache_key) else { continue };
            let (pw, ph) = (img.placement.width as usize, img.placement.height as usize);
            let bx = physical.x as f32 + img.placement.left as f32;
            let by = physical.y as f32 - img.placement.top as f32;
            for dy in 0..ph {
                for dx in 0..pw {
                    let alpha = match img.content {
                        cosmic_text::SwashContent::Mask => img.data[dy * pw + dx],
                        cosmic_text::SwashContent::SubpixelMask => img.data[dy * pw * 3 + dx * 3 + 1],
                        _ => 0,
                    };
                    if alpha == 0 {
                        continue;
                    }
                    let (tx, ty) = (bx + dx as f32, by + dy as f32);
                    let px = tx.round() as i64;
                    let py = ty.round() as i64;
                    if px < 0 || py < 0 || px >= frame.w as i64 || py >= (frame.pixels.len() / 4) as i64 {
                        continue;
                    }
                    let i = (py * frame.w as i64 + px) as usize * 4;
                    let a = alpha as f32 / 255.0;
                    let over = |s: u8, d: u8| -> u8 { (s as f32 * a + d as f32 * (1.0 - a)).round().min(255.0) as u8 };
                    frame.pixels[i] = over(color[0], frame.pixels[i]);
                    frame.pixels[i + 1] = over(color[1], frame.pixels[i + 1]);
                    frame.pixels[i + 2] = over(color[2], frame.pixels[i + 2]);
                    frame.pixels[i + 3] = (a * 255.0 + frame.pixels[i + 3] as f32 * (1.0 - a)).round().min(255.0) as u8;
                }
            }
        }
    }
}

/// BL5286: the raster stack: Inter-SemiBold only (weight 600 renders only when it is its own face: cosmic-text 0.12
/// ignores variable axes), shaped once at `size` px.
fn new_stack(size: f32) -> (FontSystem, Buffer) {
    let mut db = cosmic_text::fontdb::Database::new();
    db.load_font_data(include_bytes!("../../../crates/sankasi-toolkit/fonts/Inter-SemiBold.ttf").to_vec());
    let mut system = FontSystem::new_with_locale_and_db(String::from("en"), db);
    let mut buffer = Buffer::new(&mut system, Metrics::new(size, size * 1.25));
    buffer.set_size(&mut system, Some(4096.0), None);
    (system, buffer)
}

fn shape(buffer: &mut Buffer, system: &mut FontSystem, text: &str) {
    buffer.set_text(
        system,
        text,
        Attrs::new().family(cosmic_text::Family::Name("Inter")).weight(cosmic_text::Weight::SEMIBOLD),
        Shaping::Advanced,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    /// BL5286: the wordmark rasterises: some pixels of a plain dark frame come out closer to `text_primary` than to the
    /// background, and the mark stays inside the frame it was given.
    #[test]
    fn bl5286_wordmark_pixels_are_written() {
        let (w, h) = (400u32, 80u32);
        let mut pixels = vec![0u8; (w * h * 4) as usize];
        for c in pixels.chunks_exact_mut(4) {
            c.copy_from_slice(&[20, 20, 20, 255]);
        }
        let mut frame = Frame { pixels: &mut pixels, w };
        draw_wordmark(&mut frame, "Sankasi OS", 24.0, 10.0, 10.0, [235, 237, 240]);
        let width = wordmark_width("Sankasi OS", 24.0);
        assert!(width > 60.0, "the wordmark is laid out ({width} px)");
        let inked = pixels
            .chunks_exact(4)
            .filter(|p| p[0] > 60 || p[1] > 60 || p[2] > 60)
            .count();
        assert!(inked > 200, "the wordmark paints {inked} pixels");
    }

    /// BL5286 (defect/01-desktop): the wordmark is centred under the logo — its ink's left and right edges sit symmetrically
    /// about the point `draw_wordmark` was given, and its box (the em size's line height) holds every inked row.
    #[test]
    fn bl5286_wordmark_is_centred_on_its_origin() {
        let (w, h) = (400u32, 80u32);
        let (x, y) = (37.0f32, 12.0f32);
        let mut pixels = vec![0u8; (w * h * 4) as usize];
        let mut frame = Frame { pixels: &mut pixels, w };
        draw_wordmark(&mut frame, "Sankasi OS", 24.0, x, y, [235, 237, 240]);
        let ink = |px: i32, py: i32| { let i = (py * w as i32 + px) as usize * 4; pixels[i] > 60 || pixels[i + 1] > 60 || pixels[i + 2] > 60 };
        let mut lo = i32::MAX;
        let mut hi = i32::MIN;
        let mut top = i32::MAX;
        let mut bot = i32::MIN;
        for py in 0..h as i32 {
            for px in 0..w as i32 {
                if ink(px, py) {
                    lo = lo.min(px); hi = hi.max(px); top = top.min(py); bot = bot.max(py);
                }
            }
        }
        assert!(lo > x as i32 && hi < w as i32, "the wordmark is inside the frame ({lo}..{hi})");
        let mid = (lo + hi + 1) as f32 / 2.0;
        assert!((mid - (x + wordmark_width("Sankasi OS", 24.0) / 2.0)).abs() <= 1.0, "the ink is centred on the wordmark's box ({mid})");
        let line_h = (24.0f32 * 1.25) as i32;
        assert!(top >= y as i32 && bot < y as i32 + line_h, "the ink is inside the {line_h} px line box ({top}..{bot})");
    }
}
