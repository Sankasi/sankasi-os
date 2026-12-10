//! Drawing pieces the Music window needs beyond the shared appui helpers: generated covers (the 135 degree gradients of music.md 3.1),
//! cover pictures from files, a blurred glass backdrop (the queue panel), letter-spaced and tabular text, and the glyphs.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope
use sankasi_appui::{Rect, Rgb};
use sankasi_music::albums::Gradient;
use sankasi_toolkit::render::{rgb_to_u32, u32_to_rgb, Renderer};
use sankasi_toolkit::text::{draw_text_top, FontCache};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Coverage (0..1) of the pixel centre (px, py) of a `w` x `h` rounded rectangle with corner radius `r` (all in physical pixels).
fn coverage(px: f32, py: f32, w: f32, h: f32, r: f32) -> f32 {
    let (cx, cy) = (px.clamp(r, w - r), py.clamp(r, h - r));
    let d = ((px - cx).powi(2) + (py - cy).powi(2)).sqrt();
    (r + 0.5 - d).clamp(0.0, 1.0)
}

fn blend(dst: u32, src: Rgb, a: f32) -> u32 {
    let d = u32_to_rgb(dst);
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * a).round().clamp(0.0, 255.0) as u8;
    rgb_to_u32([m(d[0], src[0]), m(d[1], src[1]), m(d[2], src[2])])
}

/// Run `f(px_x, px_y, local_x, local_y, coverage)` for each physical pixel of the logical rect `r` with corner radius `radius` (logical).
fn each_pixel(buf: &mut Renderer, r: Rect, radius: f32, mut f: impl FnMut(&mut u32, f32, f32, f32)) {
    let k = buf.scale_f();
    let (bw, bh) = buf.size_px();
    let (x0, y0) = (buf.px(r.0), buf.px(r.1));
    let (x1, y1) = (buf.px(r.0 + r.2), buf.px(r.1 + r.3));
    let (w, h) = ((x1 - x0) as f32, (y1 - y0) as f32);
    let rr = (radius * k).min(w / 2.0).min(h / 2.0);
    let px = buf.pixels_mut();
    for y in y0.max(0)..y1.min(bh as i32) {
        for x in x0.max(0)..x1.min(bw as i32) {
            let (lx, ly) = ((x - x0) as f32 + 0.5, (y - y0) as f32 + 0.5);
            let cov = coverage(lx, ly, w, h, rr);
            if cov > 0.0 {
                f(&mut px[(y as u32 * bw + x as u32) as usize], lx / w, ly / h, cov);
            }
        }
    }
}

/// A rounded rectangle filled with a two-stop linear gradient at 135 degrees (top left to bottom right), no overlay.
pub fn gradient_rrect(buf: &mut Renderer, r: Rect, radius: f32, g: Gradient) {
    each_pixel(buf, r, radius, |p, u, v, cov| {
        let t = ((u + v) / 2.0).clamp(0.0, 1.0);
        let c = [0, 1, 2].map(|i| (g.from[i] as f32 + (g.to[i] as f32 - g.from[i] as f32) * t).round() as u8);
        *p = blend(*p, c, cov);
    });
}

/// A picture scaled to the rect `r` (cover fit: the middle of the picture), rounded.
pub struct Picture {
    pub w: u32,
    pub h: u32,
    pub rgb: Vec<u8>,
}

impl Picture {
    pub fn load(path: &Path, side: u32) -> Option<Picture> {
        let img = image::open(path).ok()?.to_rgb8();
        let (w, h) = img.dimensions();
        let s = w.min(h);
        let sq = image::imageops::crop_imm(&img, (w - s) / 2, (h - s) / 2, s, s).to_image();
        let out = image::imageops::resize(&sq, side, side, image::imageops::FilterType::Triangle);
        Some(Picture { w: side, h: side, rgb: out.into_raw() })
    }
}

pub fn picture_rrect(buf: &mut Renderer, r: Rect, radius: f32, pic: &Picture) {
    each_pixel(buf, r, radius, |p, u, v, cov| {
        let (sx, sy) = (((u * pic.w as f32) as u32).min(pic.w - 1), ((v * pic.h as f32) as u32).min(pic.h - 1));
        let i = ((sy * pic.w + sx) * 3) as usize;
        *p = blend(*p, [pic.rgb[i], pic.rgb[i + 1], pic.rgb[i + 2]], cov);
    });
}

/// BL3317: maximum number of album cover thumbnails held in the cache.
/// Eviction uses LRU when cache exceeds this limit.
pub const THUMBNAIL_CACHE_CAPACITY: usize = 200;
/// BL3317: thumbnail display size for album covers (128×128 px).
pub const THUMBNAIL_SIZE: u32 = 128;
/// BL3317: grid populate stagger duration uses base token (220 ms, look-and-feel.md §9).
pub const GRID_POPULATE_MS: u32 = 220;
/// BL3317: virtualized list buffer rows above and below visible area.
pub const VIRTUAL_BUFFER_ROWS: usize = 5;
/// BL3317: initial grid render budget (ms) for 10k-track library.
pub const INITIAL_RENDER_BUDGET_MS: u32 = 300;

/// BL3317: decoded covers by (file, side) with LRU eviction at [`THUMBNAIL_CACHE_CAPACITY`].
/// A frame never decodes; entries are evicted least-recently-used when the cache is full.
#[derive(Default)]
pub struct Pictures {
    cache: HashMap<(PathBuf, u32), Option<Picture>>,
    /// BL3317: access order for LRU eviction (most recent last).
    lru_order: Vec<(PathBuf, u32)>,
}

impl Pictures {
    pub fn get(&mut self, path: &Path, side: u32) -> Option<&Picture> {
        let key = (path.to_path_buf(), side);
        // BL3317: promote to most-recently-used on access.
        self.lru_order.retain(|k| k != &key);
        self.lru_order.push(key.clone());
        // BL3317: evict LRU entries when over capacity.
        while self.cache.len() >= THUMBNAIL_CACHE_CAPACITY && !self.lru_order.is_empty() {
            if let Some(evict_key) = self.lru_order.first().cloned() {
                self.cache.remove(&evict_key);
                self.lru_order.remove(0);
            }
        }
        self.cache.entry(key).or_insert_with(|| Picture::load(path, side)).as_ref()
    }

    /// BL3400: low memory: every decoded cover is dropped (those in view are decoded again by the frames that need them). Returns the bytes freed.
    pub fn release(&mut self) -> u64 {
        let freed = self.bytes();
        self.cache.clear();
        self.lru_order.clear();
        freed
    }

    /// The bytes the decoded covers hold.
    pub fn bytes(&self) -> u64 {
        self.cache.values().flatten().map(|p| p.rgb.len() as u64).sum()
    }

    /// BL3317: current number of cached thumbnails.
    pub fn len(&self) -> usize {
        self.cache.len()
    }
}

/// Box blur of the backdrop inside the logical rect `r`, three passes of radius `sigma_px / 1.5`, then the saturation `sat` (the glass of
/// music.md 7: blur 18, saturation 0.95), then `tint` laid over at `alpha`. Top corners rounded by `radius`.
pub fn glass(buf: &mut Renderer, r: Rect, radius_top: f32, blur: f32, sat: f32, tint: Rgb, alpha: f32) {
    let k = buf.scale_f();
    let (bw, bh) = buf.size_px();
    let (x0, y0) = (buf.px(r.0).max(0), buf.px(r.1).max(0));
    let (x1, y1) = (buf.px(r.0 + r.2).min(bw as i32), buf.px(r.1 + r.3).min(bh as i32));
    if x1 <= x0 || y1 <= y0 {
        return;
    }
    let (w, h) = ((x1 - x0) as usize, (y1 - y0) as usize);
    let mut img: Vec<[f32; 3]> = Vec::with_capacity(w * h);
    for y in y0..y1 {
        for x in x0..x1 {
            let c = u32_to_rgb(buf.pixels()[(y as u32 * bw + x as u32) as usize]);
            img.push([c[0] as f32, c[1] as f32, c[2] as f32]);
        }
    }
    let rad = ((blur * k / 1.5).round() as usize).max(1);
    for _ in 0..3 {
        img = box_pass(&img, w, h, rad, true);
        img = box_pass(&img, w, h, rad, false);
    }
    let radius = (radius_top * k).min(w as f32 / 2.0);
    let px = buf.pixels_mut();
    for y in 0..h {
        for x in 0..w {
            // only the top corners are rounded
            let cov = if (y as f32) < radius { coverage(x as f32 + 0.5, y as f32 + 0.5, w as f32, h as f32 + radius * 2.0, radius) } else { 1.0 };
            let l = {
                let c = img[y * w + x];
                0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2]
            };
            let out = [0, 1, 2].map(|i| {
                let base = l + (img[y * w + x][i] - l) * sat;
                (base * (1.0 - alpha) + tint[i] as f32 * alpha).round().clamp(0.0, 255.0) as u8
            });
            let i = ((y0 as u32 + y as u32) * bw + x0 as u32 + x as u32) as usize;
            px[i] = blend(px[i], out, cov);
        }
    }
}

fn box_pass(src: &[[f32; 3]], w: usize, h: usize, r: usize, horizontal: bool) -> Vec<[f32; 3]> {
    let mut out = vec![[0.0; 3]; w * h];
    let (len, lines) = if horizontal { (w, h) } else { (h, w) };
    for line in 0..lines {
        let at = |i: usize| if horizontal { line * w + i } else { i * w + line };
        let mut sum = [0.0f32; 3];
        for i in 0..=r.min(len - 1) {
            for c in 0..3 {
                sum[c] += src[at(i)][c];
            }
        }
        let mut count = (r.min(len - 1) + 1) as f32;
        for i in 0..len {
            for c in 0..3 {
                out[at(i)][c] = sum[c] / count;
            }
            let add = i + r + 1;
            let sub = i as isize - r as isize;
            if add < len {
                for c in 0..3 {
                    sum[c] += src[at(add)][c];
                }
                count += 1.0;
            }
            if sub >= 0 {
                for c in 0..3 {
                    sum[c] -= src[at(sub as usize)][c];
                }
                count -= 1.0;
            }
        }
    }
    out
}

/// Text with `tracking` (a fraction of the size) added after each character: the overline's +8 %.
pub fn text_tracked(buf: &mut Renderer, font: &mut FontCache, x: i32, y: i32, s: &str, c: Rgb, size: f32, tracking: f32) -> i32 {
    let mut cx = x as f32;
    for ch in s.chars() {
        let t = ch.to_string();
        draw_text_top(buf, font, cx.round() as i32, y, &t, c);
        cx += font.measure(&t) + size * tracking;
    }
    cx.round() as i32 - x
}

/// The width [`text_tracked`] draws `s` in.
pub fn tracked_width(font: &FontCache, s: &str, size: f32, tracking: f32) -> i32 {
    (s.chars().map(|c| font.measure(&c.to_string()) + size * tracking).sum::<f32>()).round() as i32
}

/// The width of text drawn with [`text_tabular`]: every digit as wide as the widest.
pub fn tabular_width(font: &FontCache, s: &str) -> i32 {
    let cell = ('0'..='9').map(|d| font.measure(&d.to_string())).fold(0.0, f32::max);
    s.chars().map(|c| if c.is_ascii_digit() { cell } else { font.measure(&c.to_string()) }).sum::<f32>().ceil() as i32
}

/// Text with tabular figures: each digit in a cell of the widest digit, so a counting number never shifts what is beside it.
pub fn text_tabular(buf: &mut Renderer, font: &mut FontCache, x: i32, y: i32, s: &str, c: Rgb) {
    let cell = ('0'..='9').map(|d| font.measure(&d.to_string())).fold(0.0, f32::max);
    let mut cx = x as f32;
    for ch in s.chars() {
        let t = ch.to_string();
        let w = font.measure(&t);
        let off = if ch.is_ascii_digit() { (cell - w) / 2.0 } else { 0.0 };
        draw_text_top(buf, font, (cx + off).round() as i32, y, &t, c);
        cx += if ch.is_ascii_digit() { cell } else { w };
    }
}

/// ease-out cubic.
pub fn ease_out(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
}

#[cfg(test)]
mod bl3400_tests {
    use super::*;

    #[test]
    fn bl3400_releasing_the_covers_drops_them_all_and_they_load_again_on_demand() {
        let dir = std::env::temp_dir().join(format!("sk-music-bl3400-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut paths = vec![];
        for i in 0..5u8 {
            let p = dir.join(format!("c{i}.png"));
            image::RgbImage::from_pixel(32, 32, image::Rgb([i * 40, 10, 200])).save(&p).unwrap();
            paths.push(p);
        }
        let mut pics = Pictures::default();
        for p in &paths {
            assert!(pics.get(p, 16).is_some());
        }
        assert_eq!(pics.len(), 5);
        let held = pics.bytes();
        assert!(held >= 5 * 16 * 16 * 3, "{held}");
        assert_eq!(pics.release(), held, "the freed bytes are what it held");
        assert_eq!((pics.len(), pics.bytes()), (0, 0));
        assert!(pics.get(&paths[2], 16).is_some(), "a cover in view loads again");
        assert_eq!(pics.len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

