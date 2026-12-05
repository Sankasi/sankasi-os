//! Drawing the map layer and the glass the sheets are made of: scanline polygons and thick lines in physical pixels, the checkerboard,
//! the pin's teardrop with its soft shadow, and the box-blurred glass.
use sankasi_appui::{Rect, Rgb};
use sankasi_toolkit::render::{rgb_to_u32, u32_to_rgb, Renderer};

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


/// Blend `c` at `a` into the physical pixel (x, y).
pub fn put(buf: &mut Renderer, x: i32, y: i32, c: Rgb, a: f32) {
    let (bw, bh) = buf.size_px();
    if x < 0 || y < 0 || x >= bw as i32 || y >= bh as i32 || a <= 0.0 {
        return;
    }
    let i = (y as u32 * bw + x as u32) as usize;
    let p = buf.pixels_mut();
    p[i] = blend(p[i], c, a.min(1.0));
}

/// A polygon (physical px points) filled with `c` at alpha `a`, even-odd, with 4 sub-scanlines of coverage per row.
pub fn fill_poly(buf: &mut Renderer, pts: &[(f32, f32)], c: Rgb, a: f32) {
    if pts.len() < 3 {
        return;
    }
    let (bw, bh) = buf.size_px();
    let (ymin, ymax) = pts.iter().fold((f32::MAX, f32::MIN), |(lo, hi), p| (lo.min(p.1), hi.max(p.1)));
    let (y0, y1) = ((ymin.floor() as i32).max(0), (ymax.ceil() as i32).min(bh as i32 - 1));
    const SUB: i32 = 4;
    let mut cover = vec![0f32; bw as usize];
    for y in y0..=y1 {
        cover.iter_mut().for_each(|v| *v = 0.0);
        let (mut lo, mut hi) = (bw as i32, -1i32);
        for s in 0..SUB {
            let sy = y as f32 + (s as f32 + 0.5) / SUB as f32;
            let mut xs: Vec<f32> = Vec::new();
            for i in 0..pts.len() {
                let (p, q) = (pts[i], pts[(i + 1) % pts.len()]);
                if (p.1 <= sy && q.1 > sy) || (q.1 <= sy && p.1 > sy) {
                    xs.push(p.0 + (sy - p.1) / (q.1 - p.1) * (q.0 - p.0));
                }
            }
            xs.sort_by(|a, b| a.partial_cmp(b).unwrap());
            for pair in xs.chunks(2) {
                if let [xa, xb] = pair {
                    let (xa, xb) = (xa.max(0.0), xb.min(bw as f32));
                    let mut x = xa.floor() as i32;
                    while (x as f32) < xb {
                        let w = ((x as f32 + 1.0).min(xb) - (x as f32).max(xa)).max(0.0);
                        if w > 0.0 && x >= 0 && x < bw as i32 {
                            cover[x as usize] += w / SUB as f32;
                            lo = lo.min(x);
                            hi = hi.max(x);
                        }
                        x += 1;
                    }
                }
            }
        }
        for x in lo.max(0)..=hi.min(bw as i32 - 1) {
            let v = cover[x as usize];
            if v > 0.0 {
                put(buf, x, y, c, a * v.min(1.0));
            }
        }
    }
}

/// A line of `width` physical px from `a` to `b`, round ends, anti-aliased by distance.
pub fn stroke_line(buf: &mut Renderer, a: (f32, f32), b: (f32, f32), width: f32, c: Rgb) {
    let (bw, bh) = buf.size_px();
    let r = width / 2.0;
    let (x0, x1) = (((a.0.min(b.0) - r - 1.0).floor() as i32).max(0), ((a.0.max(b.0) + r + 1.0).ceil() as i32).min(bw as i32 - 1));
    let (y0, y1) = (((a.1.min(b.1) - r - 1.0).floor() as i32).max(0), ((a.1.max(b.1) + r + 1.0).ceil() as i32).min(bh as i32 - 1));
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len2 = (dx * dx + dy * dy).max(1e-6);
    for y in y0..=y1 {
        for x in x0..=x1 {
            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
            let t = (((px - a.0) * dx + (py - a.1) * dy) / len2).clamp(0.0, 1.0);
            let d = ((px - (a.0 + t * dx)).powi(2) + (py - (a.1 + t * dy)).powi(2)).sqrt();
            let cov = (r + 0.5 - d).clamp(0.0, 1.0);
            if cov > 0.0 {
                put(buf, x, y, c, cov);
            }
        }
    }
}

/// A checkerboard of `cell` logical px in `a` and `b` over the logical rect `r`.
pub fn checker(buf: &mut Renderer, r: Rect, cell: i32, a: Rgb, b: Rgb) {
    let k = buf.scale_f();
    let (bw, bh) = buf.size_px();
    let (x0, y0) = (buf.px(r.0).max(0), buf.px(r.1).max(0));
    let (x1, y1) = (buf.px(r.0 + r.2).min(bw as i32), buf.px(r.1 + r.3).min(bh as i32));
    let cell_px = (cell as f32 * k).max(1.0);
    let ox = buf.px(r.0) as f32;
    let oy = buf.px(r.1) as f32;
    let p = buf.pixels_mut();
    for y in y0..y1 {
        for x in x0..x1 {
            let (cx, cy) = (((x as f32 - ox) / cell_px).floor() as i32, ((y as f32 - oy) / cell_px).floor() as i32);
            p[(y as u32 * bw + x as u32) as usize] = rgb_to_u32(if (cx + cy) % 2 == 0 { a } else { b });
        }
    }
}

/// The outline of a teardrop pin: a circle of radius `r` centred at (cx, cy) whose tip is `d` below the centre.
pub fn teardrop(cx: f32, cy: f32, r: f32, d: f32) -> Vec<(f32, f32)> {
    let half = (r / d).acos();
    let mut v = vec![(cx, cy + d)];
    // from the right tangent point, over the top, to the left one: the angle is measured from straight down
    let n = 40;
    let (a0, a1) = (half, std::f32::consts::TAU - half);
    for i in 0..=n {
        let a = a0 + (a1 - a0) * i as f32 / n as f32;
        v.push((cx + r * a.sin() * -1.0, cy + r * a.cos()));
    }
    v
}

/// A soft shadow: the silhouette `pts` offset by `dy`, blurred by `blur` px (physical), at `alpha`.
pub fn shadow(buf: &mut Renderer, pts: &[(f32, f32)], dy: f32, blur: f32, alpha: f32) {
    let (xmin, xmax) = pts.iter().fold((f32::MAX, f32::MIN), |(lo, hi), p| (lo.min(p.0), hi.max(p.0)));
    let (ymin, ymax) = pts.iter().fold((f32::MAX, f32::MIN), |(lo, hi), p| (lo.min(p.1), hi.max(p.1)));
    let m = blur.ceil() as i32 * 2 + 2;
    let (ox, oy) = (xmin.floor() as i32 - m, ymin.floor() as i32 - m);
    let (w, h) = ((xmax.ceil() as i32 + m - ox) as usize + 1, (ymax.ceil() as i32 + dy.ceil() as i32 + m - oy) as usize + 1);
    // the silhouette rasterised into a mask by a scratch renderer-free scanline
    let mut mask = vec![0f32; w * h];
    let sub = 4;
    for y in 0..h {
        for s in 0..sub {
            let sy = oy as f32 + y as f32 + (s as f32 + 0.5) / sub as f32 - dy;
            let mut xs: Vec<f32> = Vec::new();
            for i in 0..pts.len() {
                let (p, q) = (pts[i], pts[(i + 1) % pts.len()]);
                if (p.1 <= sy && q.1 > sy) || (q.1 <= sy && p.1 > sy) {
                    xs.push(p.0 + (sy - p.1) / (q.1 - p.1) * (q.0 - p.0));
                }
            }
            xs.sort_by(|a, b| a.partial_cmp(b).unwrap());
            for pair in xs.chunks(2) {
                if let [xa, xb] = pair {
                    for x in (xa.floor() as i32).max(ox)..(xb.ceil() as i32).min(ox + w as i32) {
                        let cover = ((x as f32 + 1.0).min(*xb) - (x as f32).max(*xa)).clamp(0.0, 1.0);
                        mask[y * w + (x - ox) as usize] += cover / sub as f32;
                    }
                }
            }
        }
    }
    let rad = ((blur / 2.0).round() as usize).max(1);
    for _ in 0..2 {
        for horizontal in [true, false] {
            let src = mask.clone();
            let (len, lines) = if horizontal { (w, h) } else { (h, w) };
            for line in 0..lines {
                let at = |i: usize| if horizontal { line * w + i } else { i * w + line };
                for i in 0..len {
                    let (lo, hi) = (i.saturating_sub(rad), (i + rad).min(len - 1));
                    let sum: f32 = (lo..=hi).map(|j| src[at(j)]).sum();
                    mask[at(i)] = sum / (hi - lo + 1) as f32;
                }
            }
        }
    }
    for y in 0..h {
        for x in 0..w {
            let v = mask[y * w + x];
            if v > 0.002 {
                put(buf, ox + x as i32, oy + y as i32, [0, 0, 0], alpha * v);
            }
        }
    }
}

/// BL3501: the raster `r` scaled to fill the logical rect `dest` (x, y, w, h, fractions allowed), nearest sample, over what is there.
pub fn blit_raster(buf: &mut Renderer, dest: (f32, f32, f32, f32), r: &crate::model::Raster) {
    let k = buf.scale_f();
    let (bw, bh) = buf.size_px();
    let (dx, dy, dw, dh) = (dest.0 * k, dest.1 * k, dest.2 * k, dest.3 * k);
    if dw < 1.0 || dh < 1.0 || r.w == 0 || r.h == 0 {
        return;
    }
    let (x0, y0) = ((dx.floor() as i32).max(0), (dy.floor() as i32).max(0));
    let (x1, y1) = (((dx + dw).ceil() as i32).min(bw as i32), ((dy + dh).ceil() as i32).min(bh as i32));
    let px = buf.pixels_mut();
    for y in y0..y1 {
        let sy = (((y as f32 + 0.5 - dy) / dh * r.h as f32) as i32).clamp(0, r.h as i32 - 1) as u32;
        for x in x0..x1 {
            let sx = (((x as f32 + 0.5 - dx) / dw * r.w as f32) as i32).clamp(0, r.w as i32 - 1) as u32;
            let i = ((sy * r.w + sx) * 4) as usize;
            let a = r.rgba[i + 3] as f32 / 255.0;
            if a <= 0.0 {
                continue;
            }
            let di = (y as u32 * bw + x as u32) as usize;
            px[di] = blend(px[di], [r.rgba[i], r.rgba[i + 1], r.rgba[i + 2]], a);
        }
    }
}
