//! BL504: terminal-only Noto fallback, including CBDT/PNG color emoji.
//! Glyphs are fitted and clipped to their allocated grid span, never allowed
//! to change advances or paint into another pane/row.
use fontdue::{Font, FontSettings};
use sankasi_toolkit::{
    render::{rgb_to_u32, Renderer},
    text::{FontCache, GlyphBitmap},
};
use std::{
    cell::RefCell,
    collections::HashMap,
    path::PathBuf,
    sync::{Arc, OnceLock},
};

static NOTO_PATHS: OnceLock<Vec<PathBuf>> = OnceLock::new();
static EMOJI: OnceLock<Option<Vec<u8>>> = OnceLock::new();
fn noto_paths() -> &'static [PathBuf] {
    NOTO_PATHS.get_or_init(|| {
        let mut paths = Vec::new();
        let mut dirs = vec![
            PathBuf::from("/usr/share/fonts"),
            PathBuf::from("/usr/local/share/fonts"),
        ];
        if let Some(home) = std::env::var_os("HOME") {
            dirs.push(PathBuf::from(home).join(".local/share/fonts"));
        }
        while let Some(dir) = dirs.pop() {
            let Ok(entries) = std::fs::read_dir(dir) else {
                continue;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                if entry.file_type().is_ok_and(|t| t.is_dir()) {
                    dirs.push(path);
                } else if path.file_name().and_then(|s| s.to_str()).is_some_and(|s| {
                    s.starts_with("Noto")
                        && (s.ends_with("Regular.ttf") || s.ends_with("Regular.otf"))
                }) {
                    paths.push(path);
                }
            }
        }
        paths.sort_by_key(|p| {
            let name = p.file_name().unwrap().to_string_lossy();
            (
                if name == "NotoSansMono-Regular.ttf" {
                    0
                } else if name == "NotoSans-Regular.ttf" {
                    1
                } else {
                    2
                },
                p.clone(),
            )
        });
        paths
    })
}
fn emoji_data() -> Option<&'static [u8]> {
    EMOJI
        .get_or_init(|| {
            [
                "/usr/share/fonts/truetype/noto/NotoColorEmoji.ttf",
                "/usr/share/fonts/noto/NotoColorEmoji.ttf",
                "/usr/share/fonts/google-noto-emoji/NotoColorEmoji.ttf",
            ]
            .iter()
            .find_map(|p| std::fs::read(p).ok())
        })
        .as_deref()
}
#[derive(Clone)]
struct ColorGlyph {
    width: usize,
    height: usize,
    rgba: Vec<u8>,
}
#[derive(Default)]
struct Fallbacks {
    fonts: HashMap<PathBuf, Font>,
    faces: HashMap<char, Option<PathBuf>>,
    masks: HashMap<(char, u32), GlyphBitmap>,
    emoji: HashMap<String, Option<Arc<ColorGlyph>>>,
}
thread_local! { static FALLBACKS: RefCell<Fallbacks> = RefCell::new(Fallbacks::default()); }
impl Fallbacks {
    fn mask(&mut self, ch: char, primary: &mut FontCache) -> GlyphBitmap {
        if primary.has_primary_glyph(ch) {
            return primary.glyph(ch);
        }
        let size = primary.size();
        let key = (ch, (size * 64.0).round() as u32);
        if let Some(g) = self.masks.get(&key) {
            return g.clone();
        }
        let cjk =
            sankasi_toolkit::text::cjk_fallback_font().filter(|f| f.lookup_glyph_index(ch) != 0);
        let raster = if let Some(font) = cjk {
            Some(font.rasterize(ch, size))
        } else {
            let path = self
                .faces
                .entry(ch)
                .or_insert_with(|| {
                    noto_paths().iter().find_map(|path| {
                        if self
                            .fonts
                            .get(path)
                            .is_some_and(|f| f.lookup_glyph_index(ch) != 0)
                        {
                            return Some(path.clone());
                        }
                        let data = std::fs::read(path).ok()?;
                        let face = ttf_parser::Face::parse(&data, 0).ok()?;
                        face.glyph_index(ch)?;
                        let font = Font::from_bytes(data, FontSettings::default()).ok()?;
                        self.fonts.insert(path.clone(), font);
                        Some(path.clone())
                    })
                })
                .clone();
            path.and_then(|p| self.fonts.get(&p))
                .map(|f| f.rasterize(ch, size))
        };
        let bitmap = raster
            .map(|(metrics, alpha)| GlyphBitmap { metrics, alpha })
            .unwrap_or_else(|| primary.glyph(ch));
        self.masks.insert(key, bitmap.clone());
        bitmap
    }
    fn color(&mut self, cluster: &str) -> Option<Arc<ColorGlyph>> {
        self.emoji
            .entry(cluster.into())
            .or_insert_with(|| decode_emoji(cluster).map(Arc::new))
            .clone()
    }
}
fn decode_emoji(cluster: &str) -> Option<ColorGlyph> {
    let data = emoji_data()?;
    let face = rustybuzz::Face::from_slice(data, 0)?;
    let mut input = rustybuzz::UnicodeBuffer::new();
    input.push_str(cluster);
    input.guess_segment_properties();
    let shaped = rustybuzz::shape(&face, &[], input);
    let [glyph] = shaped.glyph_infos() else {
        return None;
    };
    if glyph.glyph_id == 0 {
        return None;
    }
    let parsed = ttf_parser::Face::parse(data, 0).ok()?;
    let bitmap = parsed.glyph_raster_image(ttf_parser::GlyphId(glyph.glyph_id as u16), 128)?;
    if bitmap.format != ttf_parser::RasterImageFormat::PNG {
        return None;
    }
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bitmap.data));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().ok()?;
    let mut bytes = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut bytes).ok()?;
    let rgba = match info.color_type {
        png::ColorType::Rgba => bytes[..info.buffer_size()].to_vec(),
        png::ColorType::Rgb => bytes[..info.buffer_size()]
            .chunks_exact(3)
            .flat_map(|p| [p[0], p[1], p[2], 255])
            .collect(),
        _ => return None,
    };
    Some(ColorGlyph {
        width: info.width as usize,
        height: info.height as usize,
        rgba,
    })
}

/// Coordinates and clipping are PHYSICAL, with the primary font already at the
/// exact output scale. The common baseline comes from that primary face.
pub fn draw(
    buf: &mut Renderer,
    font: &mut FontCache,
    text: &str,
    rect: [i32; 4],
    baseline: i32,
    fg: [u8; 3],
) {
    FALLBACKS.with(|fallbacks| {
        let mut fallbacks = fallbacks.borrow_mut();
        // Prefer a color presentation for an emoji grapheme, but never replace
        // ordinary primary-font letters just because the emoji font has them.
        if text.chars().any(|c| c as u32 >= 0x2300) {
            if let Some(color) = fallbacks.color(text) {
                paint(
                    buf,
                    rect,
                    rect[0],
                    rect[1],
                    color.width,
                    color.height,
                    &color.rgba,
                    None,
                );
                return;
            }
        }
        for ch in text.chars().filter(|c| {
            unicode_width::UnicodeWidthChar::width(*c).unwrap_or(0) > 0
                || !matches!(*c, '\u{200d}' | '\u{fe0e}' | '\u{fe0f}')
        }) {
            let g = fallbacks.mask(ch, font);
            if g.metrics.width == 0 || g.metrics.height == 0 {
                continue;
            }
            let x = rect[0] + ((rect[2] - rect[0] - g.metrics.width as i32) / 2).max(0);
            let y = baseline - g.metrics.ymin - g.metrics.height as i32;
            paint(
                buf,
                rect,
                x,
                y,
                g.metrics.width,
                g.metrics.height,
                &g.alpha,
                Some(fg),
            );
        }
    });
}

/// BL9036: the soft shadow under text on glass (the shell's text shadow, compositor glass.rs `TEXT_SHADOW_ALPHA`, BL5603/BL9003): the glyph's coverage
/// painted `d` physical px to each of four sides in the opposite tone to the ink at `opacity`, then the ink on top (the caller). Outline glyphs only
/// (an emoji keeps its own colours).
pub fn draw_shadow(buf: &mut Renderer, font: &mut FontCache, text: &str, rect: [i32; 4], baseline: i32, tone: [u8; 3], opacity: f32, d: i32) {
    FALLBACKS.with(|fallbacks| {
        let mut fallbacks = fallbacks.borrow_mut();
        if text.chars().any(|c| c as u32 >= 0x2300) && fallbacks.color(text).is_some() {
            return;
        }
        for ch in text.chars().filter(|c| unicode_width::UnicodeWidthChar::width(*c).unwrap_or(0) > 0) {
            let g = fallbacks.mask(ch, font);
            if g.metrics.width == 0 || g.metrics.height == 0 {
                continue;
            }
            let x = rect[0] + ((rect[2] - rect[0] - g.metrics.width as i32) / 2).max(0);
            let y = baseline - g.metrics.ymin - g.metrics.height as i32;
            for (dx, dy) in [(d, 0), (-d, 0), (0, d), (0, -d)] {
                buf.blit_glyph_px_opacity(x + dx, y + dy, g.metrics.width as u32, g.metrics.height as u32, &g.alpha, tone, opacity);
            }
        }
    });
}

fn paint(
    buf: &mut Renderer,
    rect: [i32; 4],
    x: i32,
    y: i32,
    width: usize,
    height: usize,
    pixels: &[u8],
    fg: Option<[u8; 3]>,
) {
    let [left, top, right, bottom] = rect;
    let available_w = (right - left).max(1) as f32;
    let available_h = (bottom - top).max(1) as f32;
    let fit = (available_w / width as f32)
        .min(available_h / height as f32)
        .min(if fg.is_some() { 1.0 } else { f32::MAX });
    let w = (width as f32 * fit).round().max(1.0) as i32;
    let h = (height as f32 * fit).round().max(1.0) as i32;
    let (x, y) = if fg.is_none() || fit < 1.0 {
        (left + (right - left - w) / 2, top + (bottom - top - h) / 2)
    } else {
        (x, y)
    };
    // Normal outline glyphs are already rasterised at the exact physical
    // size. Keep the fast integer blit; only scaled fallback/emoji needs filtering.
    if let Some(fg) = fg.filter(|_| fit == 1.0) {
        if x >= left && y >= top && x + w <= right && y + h <= bottom {
            buf.blit_glyph_px(x, y, width as u32, height as u32, pixels, fg);
        } else {
            let x0 = x.max(left);
            let x1 = (x + w).min(right);
            if x1 > x0 {
                for py in y.max(top)..(y + h).min(bottom) {
                    let offset = (py - y) as usize * width + (x0 - x) as usize;
                    buf.blit_glyph_px(
                        x0,
                        py,
                        (x1 - x0) as u32,
                        1,
                        &pixels[offset..offset + (x1 - x0) as usize],
                        fg,
                    );
                }
            }
        }
        return;
    }
    let (bw, bh) = buf.size_px();
    for dy in 0..h {
        for dx in 0..w {
            let (px, py) = (x + dx, y + dy);
            if px < left
                || px >= right
                || py < top
                || py >= bottom
                || px < 0
                || py < 0
                || px >= bw as i32
                || py >= bh as i32
            {
                continue;
            }
            // Bilinear filtering in premultiplied space keeps transparent emoji
            // edges sharp without black fringes at fractional output scales.
            let sx =
                ((dx as f32 + 0.5) * width as f32 / w as f32 - 0.5).clamp(0.0, width as f32 - 1.0);
            let sy = ((dy as f32 + 0.5) * height as f32 / h as f32 - 0.5)
                .clamp(0.0, height as f32 - 1.0);
            let (ix, iy) = (sx.floor() as usize, sy.floor() as usize);
            let (fx, fy) = (sx - ix as f32, sy - iy as f32);
            let mut premul = [0.0f32; 4];
            for (xx, yy, weight) in [
                (ix, iy, (1.0 - fx) * (1.0 - fy)),
                ((ix + 1).min(width - 1), iy, fx * (1.0 - fy)),
                (ix, (iy + 1).min(height - 1), (1.0 - fx) * fy),
                ((ix + 1).min(width - 1), (iy + 1).min(height - 1), fx * fy),
            ] {
                let i = yy * width + xx;
                let (rgb, alpha) = if let Some(fg) = fg {
                    (fg, pixels[i] as f32 / 255.0)
                } else {
                    (
                        [pixels[i * 4], pixels[i * 4 + 1], pixels[i * 4 + 2]],
                        pixels[i * 4 + 3] as f32 / 255.0,
                    )
                };
                for c in 0..3 {
                    premul[c] += rgb[c] as f32 * alpha * weight;
                }
                premul[3] += alpha * weight;
            }
            let index = (py as u32 * bw + px as u32) as usize;
            let old = buf.pixels()[index];
            let rgb = std::array::from_fn(|c| {
                let shift = 16 - 8 * c;
                (premul[c] + ((old >> shift) & 255) as f32 * (1.0 - premul[3]))
                    .round()
                    .clamp(0.0, 255.0) as u8
            });
            buf.pixels_mut()[index] = rgb_to_u32(rgb);
        }
    }
}
