//! BL4345: the Sankasi OS mark: the owner's logo (design/brand/logo, chosen 3 Dec 2026: a blue, cyan and green interlocking ribbon knot), embedded from its 512 px
//! master and drawn crisp at any size and scale. A brand mark: gradient and depth are part of it; never recolour it, outline it or put it on a tile.
use crate::icons::{blit_icon, IconBitmap};
use crate::render::Renderer;
use std::cell::RefCell;
use std::collections::HashMap;

static MASTER: &[u8] = include_bytes!("../../../design/brand/logo/sankasi-logo-512.png");

/// The master's pixels as straight-alpha RGBA, decoded once per thread.
fn master() -> Option<(u32, u32, Vec<u8>)> {
    thread_local! { static M: RefCell<Option<(u32, u32, Vec<u8>)>> = const { RefCell::new(None) }; }
    M.with(|m| {
        if m.borrow().is_none() {
            let mut dec = png::Decoder::new(std::io::Cursor::new(MASTER));
            dec.set_transformations(png::Transformations::EXPAND);
            let mut r = dec.read_info().ok()?;
            let mut buf = vec![0u8; r.output_buffer_size()];
            let info = r.next_frame(&mut buf).ok()?;
            let rgba = match info.color_type {
                png::ColorType::Rgba => buf[..info.buffer_size()].to_vec(),
                png::ColorType::Rgb => buf[..info.buffer_size()].chunks(3).flat_map(|p| [p[0], p[1], p[2], 255]).collect(),
                _ => return None,
            };
            *m.borrow_mut() = Some((info.width, info.height, rgba));
        }
        m.borrow().clone()
    })
}

/// The master resampled to `dst` x `dst` by averaging every source pixel under each destination pixel (alpha-weighted).
pub fn resample(dst: u32) -> Option<Vec<u8>> {
    let (w, h, src) = master()?;
    let mut out = vec![0u8; (dst * dst * 4) as usize];
    for y in 0..dst {
        let (y0, y1) = (y * h / dst, ((y + 1) * h / dst).max(y * h / dst + 1));
        for x in 0..dst {
            let (x0, x1) = (x * w / dst, ((x + 1) * w / dst).max(x * w / dst + 1));
            let (mut r, mut g, mut b, mut a, mut n) = (0u64, 0u64, 0u64, 0u64, 0u64);
            for sy in y0..y1.min(h) {
                for sx in x0..x1.min(w) {
                    let p = &src[((sy * w + sx) * 4) as usize..][..4];
                    let al = p[3] as u64;
                    r += p[0] as u64 * al;
                    g += p[1] as u64 * al;
                    b += p[2] as u64 * al;
                    a += al;
                    n += 1;
                }
            }
            let o = ((y * dst + x) * 4) as usize;
            if a > 0 {
                out[o] = r.checked_div(a).unwrap_or(0) as u8;
                out[o + 1] = g.checked_div(a).unwrap_or(0) as u8;
                out[o + 2] = b.checked_div(a).unwrap_or(0) as u8;
                out[o + 3] = a.checked_div(n.max(1)).unwrap_or(0) as u8;
            }
        }
    }
    Some(out)
}

/// BL5236: draw the mark flattened to a single colour so it matches surrounding flat icon art.
/// The source RGBA is composited onto `colour` by its alpha channel; hue and saturation are discarded.
pub fn draw_mark_flat(buf: &mut Renderer, cx: i32, top: i32, px: u32, colour: [u8; 3]) -> bool {
    thread_local! { static CACHE: RefCell<HashMap<(u32, u32), IconBitmap>> = RefCell::new(HashMap::new()); }
    let k = buf.scale_f().ceil().max(1.0) as u32;
    let bmp = CACHE.with(|c| {
        if let Some(b) = c.borrow().get(&(px, k)) {
            return Some(b.clone());
        }
        let src_pixels = resample(px * k)?;
        // Flatten: each output pixel is `colour` at the source alpha (luminance-weighted).
        let mut flat = vec![0u8; (px * k * px * k * 4) as usize];
        for i in 0..(px * k * px * k) as usize {
            let a = src_pixels[i * 4 + 3];
            flat[i * 4] = colour[0];
            flat[i * 4 + 1] = colour[1];
            flat[i * 4 + 2] = colour[2];
            flat[i * 4 + 3] = a;
        }
        let b = IconBitmap { width: px, height: px, scale: k, pixels: flat };
        c.borrow_mut().insert((px, k), b.clone());
        Some(b)
    });
    match bmp {
        Some(b) => {
            blit_icon(buf, &b, cx - px as i32 / 2, top);
            true
        }
        None => false,
    }
}

/// Draw the mark `px` logical pixels wide, centred on `cx`, its top at `top`. Sharp at the buffer's scale. Returns whether it drew.
pub fn draw_mark(buf: &mut Renderer, cx: i32, top: i32, px: u32) -> bool {
    thread_local! { static CACHE: RefCell<HashMap<(u32, u32), IconBitmap>> = RefCell::new(HashMap::new()); }
    let k = buf.scale_f().ceil().max(1.0) as u32;
    let bmp = CACHE.with(|c| {
        if let Some(b) = c.borrow().get(&(px, k)) {
            return Some(b.clone());
        }
        let pixels = resample(px * k)?;
        let b = IconBitmap { width: px, height: px, scale: k, pixels };
        c.borrow_mut().insert((px, k), b.clone());
        Some(b)
    });
    match bmp {
        Some(b) => {
            blit_icon(buf, &b, cx - px as i32 / 2, top);
            true
        }
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_mark_is_the_blue_cyan_green_knot_and_draws_crisp_at_1x_and_2x() {
        for scale in [1.0f32, 2.0] {
            let mut r = Renderer::new_scaled_f(200, 200, scale);
            r.clear([0, 0, 0]);
            assert!(draw_mark(&mut r, 100, 50, 96));
            let (w, _) = r.size_px();
            let (mut green, mut blue, mut lit) = (0, 0, 0);
            for y in 0..(200.0 * scale) as u32 {
                for x in 0..(200.0 * scale) as u32 {
                    let p = r.pixels()[(y * w + x) as usize];
                    let (rr, gg, bb) = ((p >> 16) & 255, (p >> 8) & 255, p & 255);
                    if rr + gg + bb > 90 { lit += 1; }
                    if gg > rr + 30 && gg + 10 > bb { green += 1; }
                    if bb > rr + 30 { blue += 1; }
                }
            }
            assert!(lit as f32 > 96.0 * 96.0 * scale * scale * 0.2, "the knot covers a good part of its 96 px box at {scale}x: {lit}");
            assert!(green > 50 && blue > 50, "green and blue are both in it at {scale}x: {green} {blue}");
            // nothing outside the 96 px box (+ 1 px)
            let (x0, x1) = (((100 - 48 - 1) as f32 * scale) as u32, ((100 + 48 + 1) as f32 * scale) as u32);
            let outside = (0..(200.0 * scale) as u32).any(|y| [x0 - 2, x1 + 2].iter().any(|x| r.pixels()[(y * w + x) as usize] & 0xffffff != 0));
            assert!(!outside, "inside its box at {scale}x");
        }
    }

    #[test]
    fn the_embedded_master_is_the_1024_logos_512_resample() {
        let (w, h, px) = master().unwrap();
        assert_eq!((w, h), (512, 512));
        assert!(px.chunks(4).any(|p| p[3] == 0) && px.chunks(4).any(|p| p[3] == 255), "a transparent background, an opaque knot");
    }
}
