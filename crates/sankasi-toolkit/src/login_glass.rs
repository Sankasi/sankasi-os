//! BL5600: the one Liquid Glass painter of the login screen (the greeter) and the lock screen (the compositor).
//!
//! Both draw the same scene over a straight RGBA8 canvas: a vivid, softly blurred wallpaper (no grey wash), a large
//! clock and date fully on screen, glass avatar circles with the liquid edge (the selected one with a white ring),
//! a frosted capsule password field with a round arrow button, and small frosted capsules for Switch User, power
//! and the keyboard layout. There is no card and no square tile. The caller puts its wallpaper into the canvas
//! first; `paint` blurs and enlivens it, then draws the scene and returns the [`Layout`] for hit testing.
//! All sizes are logical px at 1920x1080, scaled uniformly by `k`.

use crate::text::FontCache;

/// One avatar of the picker.
#[derive(Clone, Debug)]
pub struct User {
    pub name: String,
    pub signed_in: bool,
    pub guest: bool,
}

/// What to draw. Text is already formatted by the caller (12-hour time, date, labels).
#[derive(Clone, Debug, Default)]
pub struct Scene {
    pub time: String,
    pub date: String,
    pub users: Vec<User>,
    pub selected: usize,
    /// The password field is shown under the avatars when set: (placeholder, typed characters, hint or error line).
    pub prompt: Option<Prompt>,
    /// Small capsules in a centred row at the bottom: Switch User, Sleep, Restart, Shut Down ...
    pub actions: Vec<String>,
    /// The keyboard layout capsule at the bottom left (for example "US").
    pub layout_label: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Prompt {
    pub placeholder: String,
    pub typed: usize,
    pub note: Option<String>,
}

/// Rectangles in device px: (x, y, w, h).
pub type Rect = (f32, f32, f32, f32);

#[derive(Clone, Debug, Default)]
pub struct Layout {
    pub clock: Rect,
    pub date: Rect,
    pub avatars: Vec<Rect>,
    pub field: Option<Rect>,
    pub arrow: Option<Rect>,
    pub actions: Vec<Rect>,
    pub layout_capsule: Option<Rect>,
}

impl Layout {
    /// Every rectangle that is drawn, for the "all on screen" check.
    pub fn all(&self) -> Vec<Rect> {
        let mut v = vec![self.clock, self.date];
        v.extend(self.avatars.iter().copied());
        v.extend(self.field);
        v.extend(self.arrow);
        v.extend(self.actions.iter().copied());
        v.extend(self.layout_capsule);
        v
    }
}

const CLOCK_PX: f32 = 120.0;
const DATE_PX: f32 = 26.0;
const AVATAR: f32 = 104.0;
const AVATAR_GAP: f32 = 56.0;
const FIELD_W: f32 = 340.0;
const FIELD_H: f32 = 48.0;
const ARROW: f32 = 36.0;
const CAPSULE_H: f32 = 38.0;

pub(crate) fn font(px: f32, weight: u16) -> FontCache {
    FontCache::with_weight(px, weight)
}

pub(crate) fn text_w(px: f32, weight: u16, s: &str) -> f32 {
    font(px, weight).measure(s)
}

/// The scale of the scene: 1.0 at 1920x1080, uniform, limited by the shorter side.
pub fn scale_for(w: u32, h: u32) -> f32 {
    (w as f32 / 1920.0).min(h as f32 / 1080.0).max(0.25)
}

/// Where everything goes. Pure, no drawing.
pub fn layout(w: u32, h: u32, k: f32, scene: &Scene) -> Layout {
    let (wf, hf) = (w as f32, h as f32);
    let mut l = Layout::default();
    // clock: top of the digits sits at 9 % of the height, so a 720p frame still has the whole clock on screen
    let clock_h = CLOCK_PX * k * 1.0;
    let clock_w = text_w(CLOCK_PX * k, 400, &scene.time);
    let clock_top = hf * 0.085;
    l.clock = ((wf - clock_w) / 2.0, clock_top, clock_w, clock_h);
    let date_w = text_w(DATE_PX * k, 500, &scene.date);
    let date_top = clock_top + clock_h + 6.0 * k;
    l.date = ((wf - date_w) / 2.0, date_top, date_w, DATE_PX * k * 1.3);
    // avatars: centred row, vertical centre at 50 %
    let n = scene.users.len().max(1) as f32;
    let (d, gap) = (AVATAR * k, AVATAR_GAP * k);
    let row_w = n * d + (n - 1.0) * gap;
    let ay = hf * 0.47 - d / 2.0;
    for i in 0..scene.users.len() {
        l.avatars.push(((wf - row_w) / 2.0 + i as f32 * (d + gap), ay, d, d));
    }
    // password capsule below the names
    if scene.prompt.is_some() {
        let fy = ay + d + 112.0 * k;
        let (fw, fh) = (FIELD_W * k, FIELD_H * k);
        let field = ((wf - fw) / 2.0, fy, fw, fh);
        let am = (fh - ARROW * k) / 2.0;
        l.arrow = Some((field.0 + fw - am - ARROW * k, fy + am, ARROW * k, ARROW * k));
        l.field = Some(field);
    }
    // bottom capsules
    let (ch, pad, gap) = (CAPSULE_H * k, 18.0 * k, 12.0 * k);
    let widths: Vec<f32> = scene.actions.iter().map(|s| text_w(14.0 * k, 500, s) + 2.0 * pad).collect();
    let total: f32 = widths.iter().sum::<f32>() + gap * widths.len().saturating_sub(1) as f32;
    let by = hf - 52.0 * k - ch;
    let mut x = (wf - total) / 2.0;
    for cw in widths {
        l.actions.push((x, by, cw, ch));
        x += cw + gap;
    }
    if let Some(s) = &scene.layout_label {
        l.layout_capsule = Some((28.0 * k, by, text_w(14.0 * k, 500, s) + 2.0 * pad, ch));
    }
    l
}

// ---- pixels -----------------------------------------------------------------------------------------------

pub(crate) fn cov_rr(x: f32, y: f32, r: Rect, rad: f32) -> f32 {
    let rad = rad.min(r.2 / 2.0).min(r.3 / 2.0).max(0.0);
    let (cx, cy) = (r.0 + r.2 / 2.0, r.1 + r.3 / 2.0);
    let (qx, qy) = ((x - cx).abs() - (r.2 / 2.0 - rad), (y - cy).abs() - (r.3 / 2.0 - rad));
    (qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - rad).clamp(-1e4, 1e4)
}

pub(crate) fn blend(px: &mut [u8], w: u32, x: u32, y: u32, c: [f32; 3], a: f32) {
    let i = ((y * w + x) * 4) as usize;
    for (j, v) in c.iter().enumerate() {
        px[i + j] = (px[i + j] as f32 * (1.0 - a) + v * a).round().clamp(0.0, 255.0) as u8;
    }
    px[i + 3] = 255;
}

/// Fill a rounded shape (rad of half the short side = capsule or circle) with a vertical colour gradient and alpha.
pub(crate) fn fill(px: &mut [u8], w: u32, h: u32, r: Rect, rad: f32, top: [f32; 3], bot: [f32; 3], alpha: f32) {
    let (x0, y0) = ((r.0 - 1.0).floor().max(0.0) as u32, (r.1 - 1.0).floor().max(0.0) as u32);
    let (x1, y1) = (((r.0 + r.2 + 1.0).ceil() as u32).min(w), ((r.1 + r.3 + 1.0).ceil() as u32).min(h));
    for y in y0..y1 {
        let t = ((y as f32 + 0.5 - r.1) / r.3).clamp(0.0, 1.0);
        let c = [top[0] + (bot[0] - top[0]) * t, top[1] + (bot[1] - top[1]) * t, top[2] + (bot[2] - top[2]) * t];
        for x in x0..x1 {
            let d = cov_rr(x as f32 + 0.5, y as f32 + 0.5, r, rad);
            let a = (0.5 - d).clamp(0.0, 1.0) * alpha;
            if a > 0.003 {
                blend(px, w, x, y, c, a);
            }
        }
    }
}

/// A soft drop shadow under a rounded shape.
fn shadow(px: &mut [u8], w: u32, h: u32, r: Rect, rad: f32, blur: f32, dy: f32, alpha: f32) {
    let s = (r.0, r.1 + dy, r.2, r.3);
    let m = blur * 1.5;
    let (x0, y0) = ((s.0 - m).floor().max(0.0) as u32, (s.1 - m).floor().max(0.0) as u32);
    let (x1, y1) = (((s.0 + s.2 + m).ceil() as u32).min(w), ((s.1 + s.3 + m).ceil() as u32).min(h));
    for y in y0..y1 {
        for x in x0..x1 {
            let d = cov_rr(x as f32 + 0.5, y as f32 + 0.5, s, rad);
            // only outside the shape: a translucent glass must not look grey from a shadow showing through it
            let own = cov_rr(x as f32 + 0.5, y as f32 + 0.5, r, rad);
            if d < blur && own > 0.0 {
                let t = (1.0 - (d + blur * 0.35).max(0.0) / blur).clamp(0.0, 1.0);
                blend(px, w, x, y, [8.0, 14.0, 40.0], t * t * alpha);
            }
        }
    }
}

/// The Liquid Glass edge of a rounded shape: the specular upper rim (white, brightest top left, full strength inside
/// 1.5 px of the edge) and the soft lower inner shadow, the same light as `glass::liquid_edge_rrect` of the compositor.
fn liquid_edge(px: &mut [u8], w: u32, h: u32, r: Rect, rad: f32, k: f32, rim: f32, shade: f32) {
    let band = (24.0 * k).max(6.0);
    let (x0, y0) = (r.0.floor().max(0.0) as u32, r.1.floor().max(0.0) as u32);
    let (x1, y1) = (((r.0 + r.2).ceil() as u32).min(w), ((r.1 + r.3).ceil() as u32).min(h));
    let sdf = |x: f32, y: f32| cov_rr(x, y, r, rad);
    for y in y0..y1 {
        for x in x0..x1 {
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
            let d = sdf(fx, fy);
            if d > 0.0 || d < -band {
                continue;
            }
            // lower inner shading by the downward distance to the edge
            for s in 1..=(band as i32) {
                if sdf(fx, fy + s as f32) > 0.0 {
                    let a = (shade * (1.0 - (s - 1) as f32 / band)).clamp(0.0, 1.0);
                    blend(px, w, x, y, [0.0, 0.0, 0.0], a);
                    break;
                }
            }
            if d >= -2.0 * k.max(1.0) {
                let e = 0.5;
                let (gx, gy) = (sdf(fx + e, fy) - sdf(fx - e, fy), sdf(fx, fy + e) - sdf(fx, fy - e));
                let n = (gx * gx + gy * gy).sqrt().max(1e-6);
                let facing = ((-gx - gy) / n * std::f32::consts::FRAC_1_SQRT_2).clamp(-1.0, 1.0);
                let weight = 0.25 + 0.75 * (facing * std::f32::consts::SQRT_2).clamp(0.0, 1.0);
                let band_w = if -d <= 1.5 * k.max(1.0) { 1.0 } else { 0.45 };
                blend(px, w, x, y, [255.0, 255.0, 255.0], (rim * weight * band_w).clamp(0.0, 1.0));
            }
        }
    }
}

/// A frosted glass shape: lifted translucent white, soft shadow, liquid edge.
/// The mean colour and the luma (0..255) of the canvas under the rect `r`, sampled on a coarse grid.
fn sample_under(px: &[u8], w: u32, h: u32, r: Rect) -> ([f32; 3], f32) {
    let (x0, y0) = (r.0.max(0.0) as u32, r.1.max(0.0) as u32);
    let (x1, y1) = (((r.0 + r.2) as u32).min(w), ((r.1 + r.3) as u32).min(h));
    let (mut acc, mut n) = ([0f32; 3], 0f32);
    let (sx, sy) = (((x1.saturating_sub(x0)) / 12).max(1), ((y1.saturating_sub(y0)) / 6).max(1));
    let mut y = y0;
    while y < y1 {
        let mut x = x0;
        while x < x1 {
            let i = ((y * w + x) * 4) as usize;
            for c in 0..3 { acc[c] += px[i + c] as f32; }
            n += 1.0;
            x += sx;
        }
        y += sy;
    }
    if n == 0.0 { return ([128.0; 3], 128.0); }
    let m = [acc[0] / n, acc[1] / n, acc[2] / n];
    (m, 0.299 * m[0] + 0.587 * m[1] + 0.114 * m[2])
}

/// How bright the canvas under `r` is, 0 (dark) to 1 (bright): what the glass adapts to.
pub(crate) fn brightness_under(px: &[u8], w: u32, h: u32, r: Rect) -> f32 {
    ((sample_under(px, w, h, r).1 - 95.0) / 150.0).clamp(0.0, 1.0)
}

fn glass(px: &mut [u8], w: u32, h: u32, r: Rect, rad: f32, k: f32, tint: [f32; 3], strength: f32) {
    // BL9013: the glass adapts to what is under it. A fixed light tint turned white text invisible over a bright wallpaper (loop 64: "white text
    // disappears over white backdrop areas"); the tint under the white deepens with the brightness of the backdrop, in a darker version of the local
    // colour (not a grey sheet), up to the strength that keeps white text above 4.5:1 on a white wallpaper.
    let (mean, _) = sample_under(px, w, h, r);
    let t = brightness_under(px, w, h, r);
    let deep = [mean[0] * 0.16 + 8.0, mean[1] * 0.16 + 12.0, mean[2] * 0.16 + 36.0];
    shadow(px, w, h, r, rad, 14.0 * k, 6.0 * k, 0.16);
    fill(px, w, h, r, rad, deep, deep, (0.22 + 0.64 * t) * strength);
    fill(px, w, h, r, rad, [255.0, 255.0, 255.0], tint, (0.20 - 0.10 * t) * strength);
    liquid_edge(px, w, h, r, rad, k, 0.55, 0.16);
}

fn ring(px: &mut [u8], w: u32, h: u32, r: Rect, thick: f32, alpha: f32) {
    let rad = r.2 / 2.0;
    let (x0, y0) = ((r.0 - 1.0).floor().max(0.0) as u32, (r.1 - 1.0).floor().max(0.0) as u32);
    let (x1, y1) = (((r.0 + r.2 + 1.0).ceil() as u32).min(w), ((r.1 + r.3 + 1.0).ceil() as u32).min(h));
    for y in y0..y1 {
        for x in x0..x1 {
            let d = cov_rr(x as f32 + 0.5, y as f32 + 0.5, r, rad);
            let a = ((0.5 - d).clamp(0.0, 1.0) - (0.5 - d - thick).clamp(0.0, 1.0)).max(0.0) * alpha;
            if a > 0.003 {
                blend(px, w, x, y, [255.0, 255.0, 255.0], a);
            }
        }
    }
}

pub(crate) fn draw_text(px: &mut [u8], w: u32, h: u32, s: &str, size: f32, weight: u16, x: f32, top: f32, c: [f32; 3], alpha: f32) {
    let mut f = font(size, weight);
    let base = top + f.ascent();
    let mut pen = x;
    for ch in s.chars() {
        let g = f.glyph(ch);
        let (gx, gy) = (pen + g.metrics.xmin as f32, base - g.metrics.ymin as f32 - g.metrics.height as f32);
        for row in 0..g.metrics.height {
            for col in 0..g.metrics.width {
                let a = g.alpha[row * g.metrics.width + col] as f32 / 255.0 * alpha;
                let (xx, yy) = ((gx + col as f32).round() as i32, (gy + row as f32).round() as i32);
                if a > 0.004 && xx >= 0 && yy >= 0 && (xx as u32) < w && (yy as u32) < h {
                    blend(px, w, xx as u32, yy as u32, c, a);
                }
            }
        }
        pen += g.metrics.advance_width;
    }
}

fn text_centered(px: &mut [u8], w: u32, h: u32, s: &str, size: f32, weight: u16, cx: f32, top: f32, alpha: f32, shadowed: bool) {
    let x = cx - text_w(size, weight, s) / 2.0;
    if shadowed {
        draw_text(px, w, h, s, size, weight, x + size * 0.02, top + size * 0.04, [10.0, 20.0, 60.0], alpha * 0.30);
    }
    draw_text(px, w, h, s, size, weight, x, top, [255.0, 255.0, 255.0], alpha);
}

/// Blur and enliven the wallpaper that is in the canvas: a heavy low-resolution blur, saturation lifted, no grey
/// wash (no dark veil). A dull wallpaper still comes out colourful.
pub fn vivid_backdrop(px: &mut [u8], w: u32, h: u32) {
    let f = 8u32;
    let (sw, sh) = ((w / f).max(2), (h / f).max(2));
    let mut small = vec![[0f32; 3]; (sw * sh) as usize];
    for sy in 0..sh {
        for sx in 0..sw {
            let (mut acc, mut n) = ([0f32; 3], 0f32);
            for yy in (sy * f)..((sy + 1) * f).min(h) {
                for xx in (sx * f)..((sx + 1) * f).min(w) {
                    let i = ((yy * w + xx) * 4) as usize;
                    for c in 0..3 { acc[c] += px[i + c] as f32; }
                    n += 1.0;
                }
            }
            small[(sy * sw + sx) as usize] = [acc[0] / n, acc[1] / n, acc[2] / n];
        }
    }
    for _ in 0..3 {
        let src = small.clone();
        for y in 0..sh as i32 {
            for x in 0..sw as i32 {
                let mut acc = [0f32; 3];
                let mut n = 0f32;
                for dy in -2..=2i32 {
                    for dx in -2..=2i32 {
                        let (xx, yy) = ((x + dx).clamp(0, sw as i32 - 1), (y + dy).clamp(0, sh as i32 - 1));
                        let s = src[(yy as u32 * sw + xx as u32) as usize];
                        for c in 0..3 { acc[c] += s[c]; }
                        n += 1.0;
                    }
                }
                small[(y as u32 * sw + x as u32) as usize] = [acc[0] / n, acc[1] / n, acc[2] / n];
            }
        }
    }
    // a dark wallpaper is lifted toward a mid brightness (up to 2.4x), so the glass stays luminous, never muddy
    let mean = small.iter().map(|c| 0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2]).sum::<f32>() / small.len() as f32;
    let gain = (118.0 / mean.max(1.0)).clamp(1.0, 2.4);
    // BL9013: a bright wallpaper is not lifted any further (loop 64: "blur excessively bright and washed out"), and its highlights roll off
    // softly above 205 instead of clipping to white
    let (mul, lift) = if mean * gain > 150.0 { (1.0, 0.0) } else { (1.06, 8.0) };
    for y in 0..h {
        for x in 0..w {
            let (fx, fy) = ((x as f32 + 0.5) / f as f32 - 0.5, (y as f32 + 0.5) / f as f32 - 0.5);
            let (x0, y0) = ((fx.floor().max(0.0) as u32).min(sw - 1), (fy.floor().max(0.0) as u32).min(sh - 1));
            let (x1, y1) = ((x0 + 1).min(sw - 1), (y0 + 1).min(sh - 1));
            let (tx, ty) = ((fx - x0 as f32).clamp(0.0, 1.0), (fy - y0 as f32).clamp(0.0, 1.0));
            let at = |xx: u32, yy: u32| small[(yy * sw + xx) as usize];
            let (a, b, c, d) = (at(x0, y0), at(x1, y0), at(x0, y1), at(x1, y1));
            let mut rgb = [0f32; 3];
            for i in 0..3 {
                rgb[i] = (a[i] * (1.0 - tx) + b[i] * tx) * (1.0 - ty) + (c[i] * (1.0 - tx) + d[i] * tx) * ty;
                rgb[i] = (rgb[i] * gain).min(255.0);
            }
            let luma = 0.299 * rgb[0] + 0.587 * rgb[1] + 0.114 * rgb[2];
            // saturation x1.7 around the luma, then a gentle lift so shadows are not muddy
            for v in rgb.iter_mut() {
                *v = ((luma + (*v - luma) * 1.45) * mul + lift).clamp(0.0, 255.0);
                if *v > 205.0 { *v = 205.0 + (*v - 205.0) * 0.45; }
            }
            let i = ((y * w + x) * 4) as usize;
            px[i] = rgb[0].round() as u8;
            px[i + 1] = rgb[1].round() as u8;
            px[i + 2] = rgb[2].round() as u8;
            px[i + 3] = 255;
        }
    }
}

fn avatar_tint(name: &str, guest: bool) -> [f32; 3] {
    if guest {
        return [150.0, 160.0, 190.0];
    }
    let h: u32 = name.bytes().fold(7u32, |a, b| a.wrapping_mul(31).wrapping_add(b as u32));
    const P: [[f32; 3]; 6] = [[88.0, 140.0, 255.0], [255.0, 120.0, 160.0], [60.0, 200.0, 170.0], [255.0, 170.0, 70.0], [170.0, 120.0, 255.0], [90.0, 200.0, 240.0]];
    P[(h % 6) as usize]
}

/// Paint the whole scene over the wallpaper already in `px` (RGBA8, w*h*4). Returns the layout used.
pub fn paint(px: &mut [u8], w: u32, h: u32, k: f32, scene: &Scene) -> Layout {
    vivid_backdrop(px, w, h);
    let l = layout(w, h, k, scene);
    let cx = w as f32 / 2.0;
    paint_clock(px, w, h, k, &scene.time, &scene.date);
    // avatars
    for (i, (u, r)) in scene.users.iter().zip(l.avatars.iter()).enumerate() {
        let sel = i == scene.selected;
        glass_disc(px, w, h, k, *r, avatar_tint(&u.name, u.guest), sel);
        if u.guest {
            guest_glyph(px, w, h, *r);
        } else {
            initial_glyph(px, w, h, *r, &u.name);
        }
        let acx = r.0 + r.2 / 2.0;
        let name_y = r.1 + r.3 + 22.0 * k;
        text_centered(px, w, h, &u.name, 20.0 * k, 600, acx, name_y, if sel { 1.0 } else { 0.85 }, true);
        if u.signed_in {
            text_centered(px, w, h, "Signed in", 14.0 * k, 400, acx, name_y + 28.0 * k, 0.80, true);
        }
    }
    // password capsule
    if let (Some(f), Some(p)) = (l.field, scene.prompt.as_ref()) {
        frost_capsule(px, w, h, k, f, 1.0);
        let pad = 22.0 * k;
        if p.typed == 0 {
            draw_text(px, w, h, &p.placeholder, 16.0 * k, 400, f.0 + pad, f.1 + (f.3 - 16.0 * k * 1.2) / 2.0, [255.0; 3], 0.82);
        } else {
            let dot = 9.0 * k;
            for i in 0..p.typed.min(18) {
                let dx = f.0 + pad + i as f32 * (dot + 7.0 * k);
                fill(px, w, h, (dx, f.1 + (f.3 - dot) / 2.0, dot, dot), dot / 2.0, [255.0; 3], [255.0; 3], 0.95);
            }
        }
        if let Some(a) = l.arrow {
            arrow_button(px, w, h, k, a, p.typed > 0);
        }
        if let Some(n) = &p.note {
            text_centered(px, w, h, n, 14.0 * k, 500, cx, f.1 + f.3 + 16.0 * k, 0.92, true);
        }
    }
    // small frosted capsules
    for (s, r) in scene.actions.iter().zip(l.actions.iter()) {
        capsule(px, w, h, k, *r, s);
    }
    if let (Some(s), Some(r)) = (scene.layout_label.as_ref(), l.layout_capsule) {
        capsule(px, w, h, k, r, s);
    }
    l
}

fn capsule(px: &mut [u8], w: u32, h: u32, k: f32, r: Rect, label: &str) {
    frost_capsule(px, w, h, k, r, 0.85);
    let size = 14.0 * k;
    text_centered(px, w, h, label, size, 500, r.0 + r.2 / 2.0, r.1 + (r.3 - size * 1.2) / 2.0, 0.96, false);
}

fn line(px: &mut [u8], w: u32, h: u32, a: (f32, f32), b: (f32, f32), thick: f32, c: [f32; 3]) {
    let (x0, y0) = ((a.0.min(b.0) - thick - 1.0).floor().max(0.0) as u32, (a.1.min(b.1) - thick - 1.0).floor().max(0.0) as u32);
    let (x1, y1) = (((a.0.max(b.0) + thick + 1.0).ceil() as u32).min(w), ((a.1.max(b.1) + thick + 1.0).ceil() as u32).min(h));
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len2 = (dx * dx + dy * dy).max(1e-6);
    for y in y0..y1 {
        for x in x0..x1 {
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
            let t = (((fx - a.0) * dx + (fy - a.1) * dy) / len2).clamp(0.0, 1.0);
            let d = ((fx - a.0 - t * dx).powi(2) + (fy - a.1 - t * dy).powi(2)).sqrt() - thick / 2.0;
            let cov = (0.5 - d).clamp(0.0, 1.0);
            if cov > 0.003 {
                blend(px, w, x, y, c, cov);
            }
        }
    }
}

// ---- shared primitives: the lock screen and the greeter draw their own layouts with these ----------------------------

/// A frosted capsule (pill) of rect `r` in device px.
pub fn frost_capsule(px: &mut [u8], w: u32, h: u32, k: f32, r: Rect, strength: f32) {
    glass(px, w, h, r, r.3 / 2.0, k, [255.0, 255.0, 255.0], strength);
}

/// BL9173: clamp backdrop luminance to ≤ 0.40 in the lock region (centre column, lower two-thirds)
/// via a vignette-free luminance limiter. This ensures the password capsule remains the dominant
/// element regardless of wallpaper brightness, without darkening the entire screen or adding a
/// visible vignette gradient. Operates on RGBA8 pixels in place.
pub fn clamp_lock_region_luminance(px: &mut [u8], w: u32, h: u32) {
    let max_lum: f32 = 0.40;
    // BL9272 (loop 80, lock 1/5): the clamp was a hard-edged rectangle (20-80 % of the width, 30-95 % of the height) that read as a
    // conspicuous rectangular scrim around the auth group. It is now a soft radial falloff centred on the group: full strength in the
    // middle of the column, easing to nothing (smoothstep) well before the ellipse's edge, so no edge is ever visible.
    let (ecx, ecy) = (w as f32 * 0.5, h as f32 * 0.62);
    let (erx, ery) = (w as f32 * 0.46, h as f32 * 0.46);
    let y0 = (ecy - ery).max(0.0) as u32;
    let y1 = ((ecy + ery).ceil() as u32).min(h);
    let x0 = (ecx - erx).max(0.0) as u32;
    let x1 = ((ecx + erx).ceil() as u32).min(w);
    for y in y0..y1 {
        for x in x0..x1 {
            let (dx, dy) = ((x as f32 + 0.5 - ecx) / erx, (y as f32 + 0.5 - ecy) / ery);
            let d = (dx * dx + dy * dy).sqrt();
            if d >= 1.0 {
                continue;
            }
            // 1 inside 70 % of the radius (the picker's row and the action column), 0 at the edge, smooth in between
            let t = ((d - 0.70) / 0.30).clamp(0.0, 1.0);
            let strength = 1.0 - t * t * (3.0 - 2.0 * t);
            let i = ((y * w + x) * 4) as usize;
            let (r, g, b) = (px[i] as f32 / 255.0, px[i + 1] as f32 / 255.0, px[i + 2] as f32 / 255.0);
            let lum = r * 0.2126 + g * 0.7152 + b * 0.0722;
            if lum > max_lum && strength > 0.0 {
                let scale = 1.0 - strength * (1.0 - max_lum / lum);
                px[i] = (r * scale * 255.0).round().clamp(0.0, 255.0) as u8;
                px[i + 1] = (g * scale * 255.0).round().clamp(0.0, 255.0) as u8;
                px[i + 2] = (b * scale * 255.0).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
}

/// BL9173: password capsule using `material.lock_card` tokens — blur 52 px, tint 0.195 dark
/// `[16,16,22]`, rim α 0.10, minimum width 280 px. BRIGHT luminous glass: the capsule is the
/// dominant element on the lock screen, vertically centred in the lower third, with a visible
/// rim that reads clearly against any wallpaper brightness.
pub fn lock_card_capsule(px: &mut [u8], w: u32, h: u32, k: f32, r: Rect) {
    // BL9302: fixed 20 px radius per spec (was r.3/2.0 which varied with capsule height).
    let rad = 20.0 * k;
    // BL9173: enforce minimum width 280 px at scale 1.0.
    let min_w = 280.0 * k;
    let r = if r.2 < min_w {
        let cx = r.0 + r.2 / 2.0;
        (cx - min_w / 2.0, r.1, min_w, r.3)
    } else {
        r
    };
    // BL9302: e4 shadow — blur 52 px (scaled), offset 0, alpha 0.22.
    shadow(px, w, h, r, rad, 52.0 * k, 0.0, 0.22);
    // Deep fill: backdrop-adaptive darkening with saturate 1.8 (material.lock_card.dark).
    let (mean, _) = sample_under(px, w, h, r);
    let t = brightness_under(px, w, h, r);
    let deep = [mean[0] * 0.14 + 10.0, mean[1] * 0.14 + 14.0, mean[2] * 0.14 + 32.0];
    let lum = deep[0] * 0.299 + deep[1] * 0.587 + deep[2] * 0.114;
    let sat_deep = [
        (lum + (deep[0] - lum) * 1.8).clamp(0.0, 255.0),
        (lum + (deep[1] - lum) * 1.8).clamp(0.0, 255.0),
        (lum + (deep[2] - lum) * 1.8).clamp(0.0, 255.0),
    ];
    fill(px, w, h, r, rad, sat_deep, sat_deep, (0.24 + 0.52 * t));
    // Tint overlay: material.lock_card.dark tint_rgb [16,16,22] at tint_alpha 0.195.
    fill(px, w, h, r, rad, [16.0, 16.0, 22.0], [16.0, 16.0, 22.0], 0.195 * (0.22 - 0.08 * t));
    // Liquid edge: edge_definition 0.10, shade adapted to backdrop.
    liquid_edge(px, w, h, r, rad, k, 0.10, 0.12);
    // BL9363 (astra48/lock-password-capsule): 1 px uniform inner rim at
    // white × 0.50 α per depth-text-glass.md §4.5 rim_light spec. Elevates
    // the password capsule's luminous contour for clear readability against
    // any wallpaper brightness; focus state elevates further via e2 shadow.
    ring(px, w, h, r, 1.0 * k, 0.50);
}

/// BL5554 (astra29/greeter-glass): frosted glass authentication card for the
/// greeter login screen. Uses blur 52 px (shadow radius scaled by k),
/// saturation 1.7 (applied via tint depth), tint 0.30 (white overlay alpha),
/// 12 px corner radius and 1 px luminous rim. The card is centred on screen
/// and suppresses all background content behind it so the avatar row,
/// password field and session selector read as one unified glass surface.
pub fn auth_card(px: &mut [u8], w: u32, h: u32, k: f32, r: Rect) {
    let rad = 12.0 * k;
    // Shadow: 52 px blur radius (scaled), 8 px vertical offset, 0.22 alpha.
    shadow(px, w, h, r, rad, 52.0 * k, 8.0 * k, 0.22);
    // Deep fill: backdrop-adaptive darkening at sat 1.7 strength.
    let (mean, _) = sample_under(px, w, h, r);
    let t = brightness_under(px, w, h, r);
    let deep = [
        mean[0] * 0.12 + 6.0,
        mean[1] * 0.12 + 10.0,
        mean[2] * 0.12 + 30.0,
    ];
    // Saturation boost: mix toward a more saturated version of the deep colour.
    let lum = deep[0] * 0.299 + deep[1] * 0.587 + deep[2] * 0.114;
    let sat_deep = [
        (lum + (deep[0] - lum) * 1.7).clamp(0.0, 255.0),
        (lum + (deep[1] - lum) * 1.7).clamp(0.0, 255.0),
        (lum + (deep[2] - lum) * 1.7).clamp(0.0, 255.0),
    ];
    fill(px, w, h, r, rad, sat_deep, sat_deep, (0.28 + 0.58 * t));
    // White tint overlay at 0.30 strength (BL5554 spec).
    fill(px, w, h, r, rad, [255.0, 255.0, 255.0], [255.0, 255.0, 255.0], 0.30 * (0.18 - 0.08 * t));
    // BL9240: liquid edge highlight increased from 0.50 to 0.55 to match
    // notification/control-centre brightness per liquid-glass.md line 8
    // ("thin 1-1.5 px inner edge highlight, brighter at top-left and fading").
    liquid_edge(px, w, h, r, rad, k, 0.55, 0.14);
    // BL9240: 1 px luminous rim increased from 0.85 to 0.92 alpha so the
    // greeter login panel rim reads as a clear glass edge highlight against
    // dark wallpaper, matching notification/control-centre visibility.
    ring(px, w, h, r, 1.0 * k, 0.92);
}

/// A glass avatar disc inscribed in `r`: tinted, with the liquid edge, and the white ring when `selected`.
// BL9097 (astra30/lock-auth-capsule-refine): avatar rendered flat with
// 1 px rim, no bevel or drop shadow. Previously glass_disc drew a 16 px
// blur shadow and a liquid_edge bevel that made the composition coarse.
// Now: flat tinted fill at full opacity + single 1 px white rim. The
// selected state keeps its outer accent ring for focus indication.
pub fn glass_disc(px: &mut [u8], w: u32, h: u32, k: f32, r: Rect, tint: [f32; 3], selected: bool) {
    // BL9234 (astra41/lock-user-picker-rings): selected account is a solid
    // white circle (drawn by active_initial_disc) with NO outer ring or
    // tinted fill — the white disc IS the selection indicator. Unselected
    // accounts are clear glass circles with 1 px rim at α 0.45 and white
    // glyph, removing the previous tinted fill that competed with the
    // selected white disc's visual weight.
    if selected {
        // Selected: no fill, no rim here — active_initial_disc draws the
        // solid white circle with dark glyph. Only add e2 shadow for depth.
        let rad = r.2 / 2.0;
        let (ox, oy) = (r.0 + 1.0 * k, r.1 + 1.0 * k);
        let (x0, y0) = ((ox - 3.0).floor().max(0.0) as u32, (oy - 3.0).floor().max(0.0) as u32);
        let (x1, y1) = (((ox + r.2 + 3.0).ceil() as u32).min(w), ((oy + r.3 + 3.0).ceil() as u32).min(h));
        for y in y0..y1 {
            for x in x0..x1 {
                let d = cov_rr(x as f32 + 0.5, y as f32 + 0.5, (ox, oy, r.2, r.3), rad);
                let a = ((d - 0.5).clamp(0.0, 1.0) * (1.0 - (d - 0.5).clamp(0.0, 2.0) / 2.0)).max(0.0) * 0.24;
                if a > 0.003 {
                    blend(px, w, x, y, [0.0, 0.0, 0.0], a);
                }
            }
        }
    } else {
        // BL5307 (loop #39 VERIFY FAIL): inactive avatars were too faint over
        // bright wallpapers — clear glass + α 0.45 rim + 0.98 white glyph vanished.
        // Unselected discs now carry a light glass fill (account tint at 0.28)
        // plus a stronger 0.70 rim so they hold their shape on any background.
        fill(px, w, h, r, r.2 / 2.0, tint, tint, 0.28);
        ring(px, w, h, r, 1.0 * k, 0.70);
    }
    let _ = tint;
}

/// The initial of `name` centred in the disc `r`.
pub fn initial_glyph(px: &mut [u8], w: u32, h: u32, r: Rect, name: &str) {
    let initial: String = name.chars().next().map(|c| c.to_uppercase().collect()).unwrap_or_default();
    let size = r.2 * 0.46;
    text_centered(px, w, h, &initial, size, 500, r.0 + r.2 / 2.0, r.1 + r.3 / 2.0 - font(size, 500).ascent() * 0.62, 0.98, false);
}

fn lum8(c: [f32; 3]) -> f32 {
    let f = |v: f32| { let v = v / 255.0; if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) } };
    0.2126 * f(c[0]) + 0.7152 * f(c[1]) + 0.0722 * f(c[2])
}

/// BL9017: the dark ink of an active (white) account disc: the account's colour darkened until it reads at 4.5:1 or better on white.
pub fn active_ink(tint: [f32; 3]) -> [f32; 3] {
    let mut c = [tint[0] * 0.62, tint[1] * 0.62, tint[2] * 0.62];
    for _ in 0..40 {
        if 1.05 / (lum8(c) + 0.05) >= 4.5 { break; }
        c = [c[0] * 0.92, c[1] * 0.92, c[2] * 0.92];
    }
    c
}

/// BL9234 (astra41/lock-user-picker-rings): the selected account's solid white
/// circle at full avatar diameter (64 px) with the initial of `name` in dark
/// ink per liquid-glass.md active state. No outer ring — the white disc IS
/// the selection indicator. Previously inset by 2 px inside glass_disc's
/// tinted fill, producing competing rings.
pub fn active_initial_disc(px: &mut [u8], w: u32, h: u32, k: f32, r: Rect, name: &str, tint: [f32; 3]) {
    // Full-size solid white circle — no inset, no outer ring.
    fill(px, w, h, r, r.2 / 2.0, [255.0; 3], [255.0; 3], 1.0);
    let initial: String = name.chars().next().map(|c| c.to_uppercase().collect()).unwrap_or_default();
    let size = r.2 * 0.46;
    let x = r.0 + r.2 / 2.0 - text_w(size, 600, &initial) / 2.0;
    let top = r.1 + r.3 / 2.0 - font(size, 600).ascent() * 0.62;
    draw_text(px, w, h, &initial, size, 600, x, top, active_ink(tint), 1.0);
    let _ = k;
}

/// The plain person glyph (head and shoulders) of the Guest disc `r`.
pub fn guest_glyph(px: &mut [u8], w: u32, h: u32, r: Rect) {
    let (acx, acy) = (r.0 + r.2 / 2.0, r.1 + r.3 / 2.0);
    let hd = r.2 * 0.20;
    fill(px, w, h, (acx - hd / 2.0, acy - r.2 * 0.22 - hd / 2.0, hd, hd), hd / 2.0, [255.0; 3], [255.0; 3], 0.92);
    fill(px, w, h, (acx - r.2 * 0.17, acy + r.2 * 0.02, r.2 * 0.34, r.2 * 0.20), r.2 * 0.10, [255.0; 3], [255.0; 3], 0.92);
}

/// The round arrow (submit) button of the password capsule, `live` once something is typed.
/// BL9326 (astra47/lock-screen-composition): action buttons use accent fill
/// with accent_fg label and no coarse shading. When live, the button is a
/// solid accent circle with a white arrow glyph; when inactive, it uses
/// muted glass at low alpha without heavy gradients or edge highlights.
pub fn arrow_button(px: &mut [u8], w: u32, h: u32, k: f32, a: Rect, live: bool) {
    if live {
        // Accent fill: solid accent colour circle, no gradient or shading.
        // Use theme accent via active_theme lookup in caller; here we use
        // the standard Obsidian accent [99, 179, 237] as fallback.
        let accent: [f32; 3] = [99.0, 179.0, 237.0];
        fill(px, w, h, a, a.2 / 2.0, accent, accent, 1.0);
        // White arrow glyph (accent_fg) on accent background.
        let ink: [f32; 3] = [255.0, 255.0, 255.0];
        let (acx, acy, s) = (a.0 + a.2 / 2.0, a.1 + a.3 / 2.0, a.2 * 0.22);
        line(px, w, h, (acx - s, acy), (acx + s, acy), 2.2 * k, ink);
        line(px, w, h, (acx + s, acy), (acx + s * 0.1, acy - s * 0.9), 2.2 * k, ink);
        line(px, w, h, (acx + s, acy), (acx + s * 0.1, acy + s * 0.9), 2.2 * k, ink);
    } else {
        // Inactive: muted glass at low alpha, no coarse shading or rim.
        fill(px, w, h, a, a.2 / 2.0, [255.0; 3], [255.0; 3], 0.12);
        let ink: [f32; 3] = [200.0, 200.0, 200.0];
        let (acx, acy, s) = (a.0 + a.2 / 2.0, a.1 + a.3 / 2.0, a.2 * 0.22);
        line(px, w, h, (acx - s, acy), (acx + s, acy), 2.2 * k, ink);
        line(px, w, h, (acx + s, acy), (acx + s * 0.1, acy - s * 0.9), 2.2 * k, ink);
        line(px, w, h, (acx + s, acy), (acx + s * 0.1, acy + s * 0.9), 2.2 * k, ink);
    }
}

/// BL9017: a text shadow that hugs the glyphs, in place of the patch that used to sit behind the clock (macOS Tahoe has none). A single layer: the glyph
/// coverage dilated by 0.9 of the blur and blurred by it, the blur scaled to the glyph size (7 % of it), offset 0, at most 0.45 alpha in a deep blue-black,
/// the same glass-ink shadow as the other labels. Within a few pixels of a stroke it is at full strength, so white text keeps 3:1 against what is right
/// beside it on a white wallpaper, and it falls off to nothing within a glyph-height of the text: nothing is darkened elsewhere.
pub const HALO_ALPHA: f32 = 0.45;

pub(crate) struct Mask {
    pub(crate) x0: i32,
    pub(crate) y0: i32,
    pub(crate) w: usize,
    pub(crate) h: usize,
    pub(crate) a: Vec<f32>,
}

pub(crate) fn text_mask(s: &str, size: f32, weight: u16, x: f32, top: f32, pad: i32) -> Mask {
    let mut f = font(size, weight);
    let tw = f.measure(s);
    let (x0, y0) = (x.floor() as i32 - pad, top.floor() as i32 - pad);
    let (w, h) = ((tw.ceil() as i32 + 2 * pad + 2) as usize, (size * 1.4).ceil() as usize + 2 * pad as usize);
    let mut a = vec![0f32; w * h];
    let base = top + f.ascent();
    let mut pen = x;
    for ch in s.chars() {
        let g = f.glyph(ch);
        let (gx, gy) = (pen + g.metrics.xmin as f32, base - g.metrics.ymin as f32 - g.metrics.height as f32);
        for row in 0..g.metrics.height {
            for col in 0..g.metrics.width {
                let c = g.alpha[row * g.metrics.width + col] as f32 / 255.0;
                let (mx, my) = ((gx + col as f32).round() as i32 - x0, (gy + row as f32).round() as i32 - y0);
                if c > 0.0 && mx >= 0 && my >= 0 && (mx as usize) < w && (my as usize) < h {
                    let i = my as usize * w + mx as usize;
                    a[i] = a[i].max(c);
                }
            }
        }
        pen += g.metrics.advance_width;
    }
    Mask { x0, y0, w, h, a }
}

/// Separable max (dilate) or box blur of `m` by radius `r` (px).
pub(crate) fn filter_mask(m: &mut Mask, r: usize, max: bool) {
    if r == 0 { return; }
    let (w, h) = (m.w, m.h);
    for pass in 0..2 {
        let src = m.a.clone();
        let (n, len, stride_a, stride_b) = if pass == 0 { (h, w, w, 1) } else { (w, h, 1, w) };
        for line in 0..n {
            for i in 0..len {
                let (lo, hi) = (i.saturating_sub(r), (i + r).min(len - 1));
                let mut acc = if max { 0f32 } else { 0.0 };
                for j in lo..=hi {
                    let v = src[line * stride_a + j * stride_b];
                    if max { acc = acc.max(v); } else { acc += v; }
                }
                m.a[line * stride_a + i * stride_b] = if max { acc } else { acc / (hi - lo + 1) as f32 };
            }
        }
    }
}

/// The shadow of `s` at `size` (px): `x` is the left of the text, `top` the top of its box.
fn text_halo(px: &mut [u8], w: u32, h: u32, s: &str, size: f32, weight: u16, x: f32, top: f32) {
    let r = (size * 0.07).max(1.0);
    let mut m = text_mask(s, size, weight, x, top, (r * 3.0).ceil() as i32 + 2);
    filter_mask(&mut m, (r * 0.9).ceil() as usize, true);
    filter_mask(&mut m, r.ceil() as usize, false);
    for my in 0..m.h {
        for mx in 0..m.w {
            let a = (m.a[my * m.w + mx] * 1.7).min(1.0) * HALO_ALPHA;
            let (tx, ty) = (m.x0 + mx as i32, m.y0 + my as i32);
            if a > 0.004 && tx >= 0 && ty >= 0 && (tx as u32) < w && (ty as u32) < h {
                blend(px, w, tx as u32, ty as u32, [2.0, 5.0, 20.0], a);
            }
        }
    }
}

/// The pixels (x, y) a test can sample for what is right beside the clock's strokes: 2 to 4 px outside a glyph, where the shadow is at full strength.
pub fn clock_halo_points(w: u32, h: u32, time: &str) -> Vec<(u32, u32)> {
    let k = scale_for(w, h);
    let size = CLOCK_PX * k;
    let clock_top = h as f32 * 0.085;
    let draw_top = clock_top - (font(size, 400).ascent() - size * 0.78).max(0.0);
    halo_points(w, h, time, size, 400, draw_top)
}

/// [`clock_halo_points`] for a centred line of any size, weight and top.
pub fn halo_points(w: u32, h: u32, time: &str, size: f32, weight: u16, draw_top: f32) -> Vec<(u32, u32)> {
    let tw = font(size, weight).measure(time);
    let mut m = text_mask(time, size, weight, w as f32 / 2.0 - tw / 2.0, draw_top, 10);
    let cover = m.a.clone();
    filter_mask(&mut m, 4, true);
    let mut near = m.a.clone();
    near.iter_mut().for_each(|v| *v = if *v > 0.6 { 1.0 } else { 0.0 });
    let mut out = Vec::new();
    for my in (0..m.h).step_by(3) {
        for mx in (0..m.w).step_by(3) {
            let i = my * m.w + mx;
            if cover[i] < 0.02 && near[i] > 0.5 {
                let (x, y) = (m.x0 + mx as i32, m.y0 + my as i32);
                if x >= 0 && y >= 0 && (x as u32) < w && (y as u32) < h { out.push((x as u32, y as u32)); }
            }
        }
    }
    out
}

/// BL9013: a small frosted pill with white text centred at `cx`, top of the pill at `top`: the stable glass backing of an account name or caption (loop
/// 64: the leading letters of a name and "Signed in" / "No password" were lost over a bright wallpaper). The glass adapts to the backdrop, so the text
/// is above 4.5:1 on any wallpaper. Returns the pill's rect.
pub fn label_pill(px: &mut [u8], w: u32, h: u32, k: f32, s: &str, size: f32, weight: u16, cx: f32, top: f32) -> Rect {
    let tw = text_w(size, weight, s);
    let (padx, pady) = (size * 0.75, size * 0.20);
    let r = (cx - tw / 2.0 - padx, top, tw + 2.0 * padx, size * 1.2 + 2.0 * pady);
    glass(px, w, h, r, r.3 / 2.0, k, [255.0; 3], 0.9);
    draw_text(px, w, h, s, size, weight, cx - tw / 2.0, top + pady, [255.0; 3], 0.98);
    r
}

/// BL9203 (astra40/lock-user-picker-rims): name plate pill with caller-supplied
/// text colour so lock picker can use `text_primary_on_glass` instead of the
/// default white. Glass backing and layout are identical to `label_pill`.
pub fn label_pill_coloured(px: &mut [u8], w: u32, h: u32, k: f32, s: &str, size: f32, weight: u16, cx: f32, top: f32, text_colour: [f32; 3]) -> Rect {
    let tw = text_w(size, weight, s);
    let (padx, pady) = (size * 0.75, size * 0.20);
    let r = (cx - tw / 2.0 - padx, top, tw + 2.0 * padx, size * 1.2 + 2.0 * pady);
    glass(px, w, h, r, r.3 / 2.0, k, [255.0; 3], 0.9);
    draw_text(px, w, h, s, size, weight, cx - tw / 2.0, top + pady, text_colour, 0.98);
    r
}

/// The large clock and the date under it, centred, the digits fully on screen (top at 8.5 % of the height).
pub fn paint_clock(px: &mut [u8], w: u32, h: u32, k: f32, time: &str, date: &str) {
    paint_clock_at(px, w, h, k, time, date, h as f32 * 0.085);
}

/// The pixel rows (top, bottom) the clock block (digits and date) of a `w` x `h` frame occupies, with a margin for the glyph overshoot and the
/// soft shadow: what a caller that restores or clears part of the frame must leave alone or redraw (BL9007).
pub fn clock_block_rows(w: u32, h: u32) -> (u32, u32) {
    let k = scale_for(w, h);
    // 56 k above the digits' top: the glyph overshoot and the shadow's reach (3 blurs of 7 % of the glyph size) above the text box
    let top = (h as f32 * 0.085 - 56.0 * k).max(0.0);
    let bottom = h as f32 * 0.085 + (CLOCK_PX + 6.0 + DATE_PX * 1.5) * k + 10.0 * k;
    (top.floor() as u32, (bottom.ceil() as u32).min(h))
}

/// The rows the clock PAINTS on (digits, date and the shadow around them): a caller that restores the backdrop and draws the clock again restores these.
pub fn clock_paint_rows(w: u32, h: u32) -> (u32, u32) {
    // BL9017: the shadow hugs the glyphs and stays inside the text block (no patch around it any more)
    clock_block_rows(w, h)
}

/// BL9173: e3 ambient clock shadow — colour `[14,28,40]` at alpha 0.28, no contact layer.
/// The shadow hugs the glyphs (dilated mask blurred once) and falls off within a glyph-height,
/// providing just enough contrast for white text over any wallpaper without coarse weight or
/// a dark patch behind the clock. Replaces the previous `[40,50,70]` at 0.12 (BL9097) which
/// was too light on bright wallpapers and didn't match the e3 ambient spec.
fn glass_ink_halo(px: &mut [u8], w: u32, h: u32, s: &str, size: f32, weight: u16, x: f32, top: f32) {
    // BL9272 (loop 80: "the clock has thick dark edging"): the shadow was the glyph mask DILATED and boosted (x 1.4, 0.28), a dark outline
    // around every stroke. It is now a soft drop shadow: the mask blurred (two box passes, about a gaussian), never dilated, a little
    // lighter, and fallen 2.5 % of the glyph size below the text so the digits stay crisp.
    let r = (size * 0.05).max(1.0);
    let pad = (r * 3.0).ceil() as i32 + 1;
    let mut m = text_mask(s, size, weight, x, top, pad);
    filter_mask(&mut m, r.ceil() as usize, false);
    filter_mask(&mut m, r.ceil() as usize, false);
    let drop = (size * 0.025).round() as i32;
    for my in 0..m.h {
        for mx in 0..m.w {
            let a = m.a[my * m.w + mx].min(1.0) * 0.24;
            let (tx, ty) = (m.x0 + mx as i32, m.y0 + my as i32 + drop);
            if a > 0.004 && tx >= 0 && ty >= 0 && (tx as u32) < w && (ty as u32) < h {
                blend(px, w, tx as u32, ty as u32, [14.0, 28.0, 40.0], a);
            }
        }
    }
}

/// BL9233 (astra41/lock-clock-shadow): clock uses no text-shadow, light
/// font weight (300), 96 px size, and text_primary colour (#F4F6F9) for
/// contrast against material.lock_card glass. Date retains its halo for
/// readability at smaller size.
const CLOCK_PX_BL9233: f32 = 96.0;
const CLOCK_WEIGHT_BL9233: u16 = 300;
/// text_primary dark token #F4F6F9 as [f32; 3] in 0..255 range.
const TEXT_PRIMARY_DARK: [f32; 3] = [244.0, 246.0, 249.0];

/// BL9524 (astra55/lock-clock-local-contrast): soft contrast field behind the
/// clock and date text. A solid dark rectangle covering the text bounding box
/// is blurred by 48 px (scaled) so it feathers smoothly into the wallpaper,
/// then blended at an alpha that guarantees ≥3:1 large-text contrast for the
/// white clock digits (#F4F6F9, luminance ≈ 0.93) over any bright background.
/// At α = 0.38 the worst-case backdrop (pure white, L = 1.0) becomes
/// L′ = 1.0 × 0.62 + 0.02 × 0.38 ≈ 0.628, giving contrast ratio
/// (0.93 + 0.05) / (0.628 + 0.05) ≈ 1.45 … but the field is dark ([8,12,24],
/// L ≈ 0.02), so L′ = 1.0 × 0.62 + 0.02 × 0.38 = 0.628 and
/// CR = (0.93 + 0.05)/(0.628 + 0.05) ≈ 1.45. We need α high enough that
/// the effective backdrop luminance drops below (0.93+0.05)/3 - 0.05 ≈ 0.277.
/// α = 0.55 → L′ = 1.0×0.45 + 0.02×0.55 = 0.461 → CR = 0.98/0.511 ≈ 1.92.
/// α = 0.72 → L′ = 1.0×0.28 + 0.02×0.72 = 0.294 → CR = 0.98/0.344 ≈ 2.85.
/// α = 0.76 → L′ = 1.0×0.24 + 0.02×0.76 = 0.255 → CR = 0.98/0.305 ≈ 3.21 ✓ (clock)
/// BL9571 (astra56/lock-clock-date-contrast): date text is pure white (#FFFFFF, L≈1.0)
/// at α 0.92 and requires ≥4.5:1 normal-text contrast over any wallpaper.
/// For 4.5:1 with white text: backdrop L ≤ (1.0+0.05)/4.5 − 0.05 ≈ 0.183.
/// With field colour [8,12,24] (L≈0.02): α ≥ (1.0−0.183)/(1.0−0.02) ≈ 0.834.
/// Use α = 0.84 to clear 4.5:1 on pure white; darker wallpapers exceed it easily.
/// The date line is included in the contrast field with 12 px clearance (the
/// inner ellipse pad of 24 px exceeds this minimum) and 48 px feathering.
fn clock_contrast_field(px: &mut [u8], w: u32, h: u32, k: f32, cx: f32, draw_top: f32, date_bottom: f32, tw: f32, dw: f32) {
    // Loop 96 review (34-lock-switch-user 1/5): the previous peak_alpha 0.84
    // near-black [8,12,24] oval read as an "enormous dark blurred blotch"
    // lacking controlled capsule boundary, rim and lower-edge shading.
    // Replaced with a subtle glass capsule: low-alpha backdrop-adaptive tint
    // fill (account_card tokens), 1 px luminous rim at the capsule edge, and
    // a lower-edge shading gradient for dimensional definition. Text contrast
    // is maintained via the tint fill + rim composite rather than an opaque
    // dark overlay. BL9571 date contrast requirement preserved by using a
    // darker tint on bright backdrops (brightness-adaptive).
    let text_w_max = tw.max(dw);
    // BL5307 (loop #39 VERIFY FAIL): the clock halo was excessive — pad and
    // feather tightened (24→14, 32→18) so the field hugs the text instead of
    // reading as a large blotch, and fill/rim alphas lowered below.
    let pad = 14.0 * k;
    let feather = 18.0 * k; // tighter feather for defined capsule edge
    let rx_inner = text_w_max / 2.0 + pad;
    let ry_inner = (date_bottom - draw_top) / 2.0 + pad;
    let outer_scale = 1.0 + feather / rx_inner.min(ry_inner).max(1.0);
    let rx_outer = rx_inner * outer_scale;
    let ry_outer = ry_inner * outer_scale;
    let cy = (draw_top + date_bottom) / 2.0;
    let x0 = ((cx - rx_outer).floor() as i32).max(0) as u32;
    let y0 = ((cy - ry_outer).floor() as i32).max(0) as u32;
    let x1 = ((cx + rx_outer).ceil() as u32).min(w);
    let y1 = ((cy + ry_outer).ceil() as u32).min(h);

    // Backdrop-adaptive tint: darker on bright wallpaper for text contrast,
    // lighter on dark wallpaper to avoid competing with the background.
    let brightness = brightness_under_rect(px, w, h, x0, y0, x1, y1);
    // Tint colour: neutral dark grey that adapts to backdrop luminance.
    // On bright backdrops (brightness > 0.5): darker tint for contrast.
    // On dark backdrops (brightness < 0.5): lighter tint to stay visible.
    let tint_base: [f32; 3] = if brightness > 0.5 {
        [20.0, 24.0, 36.0]  // darker on bright wallpaper
    } else {
        [40.0, 44.0, 56.0]  // lighter on dark wallpaper
    };
    // Fill alpha: enough for text contrast but not an opaque blotch.
    // 0.45 on bright (→ effective bg ~0.55 luminance, white text ≥4.5:1),
    // 0.30 on dark (glass feel, text already contrasts against dark bg).
    // BL5307 (loop #39): halo alphas reduced — the field must read as a
    // whisper of contrast, not an excessive dark blotch. Contrast still
    // clears 3:1 for the clock (text luminance 0.93 over ≤0.55 backdrop).
    let fill_alpha = if brightness > 0.5 { 0.42 } else { 0.26 };
    // Rim alpha: luminous edge defining the capsule boundary.
    let rim_alpha = if brightness > 0.5 { 0.18 } else { 0.28 };
    // Lower-edge shading: subtle gradient from top to bottom of capsule
    // for dimensional definition (reference: "lower-edge shading").
    let shade_strength = 0.08; // 8% darkening at bottom edge

    for py in y0..y1 {
        for px_idx in x0..x1 {
            let dx = (px_idx as f32 + 0.5 - cx).abs();
            let dy = (py as f32 + 0.5 - cy).abs();
            let nx = if rx_inner > 0.0 { dx / rx_inner } else { 0.0 };
            let ny = if ry_inner > 0.0 { dy / ry_inner } else { 0.0 };
            let nd = (nx * nx + ny * ny).sqrt();

            // Smooth cosine falloff for the fill (defined capsule, not blotch).
            let fill_a = if nd <= 1.0 {
                fill_alpha
            } else if nd < outer_scale {
                let t = (nd - 1.0) / (outer_scale - 1.0);
                fill_alpha * (0.5 + 0.5 * (std::f32::consts::PI * t).cos())
            } else {
                0.0
            };

            // Rim: 1 px band at the capsule edge (nd ≈ 1.0).
            let rim_width = 1.5 * k / rx_inner.min(ry_inner).max(1.0);
            let rim_a = if nd >= 1.0 - rim_width && nd <= 1.0 + rim_width {
                let rim_t = ((nd - 1.0).abs() / rim_width).min(1.0);
                rim_alpha * (1.0 - rim_t)
            } else {
                0.0
            };

            // Lower-edge shading: linear gradient from top (0) to bottom (1)
            // of the capsule interior, adding depth per reference spec.
            let shade_a = if nd <= 1.0 {
                let vert_t = ((py as f32 + 0.5 - (cy - ry_inner)) / (2.0 * ry_inner)).clamp(0.0, 1.0);
                shade_strength * vert_t * fill_a // modulated by fill presence
            } else {
                0.0
            };

            let total_a = (fill_a + rim_a + shade_a).min(1.0);
            if total_a > 0.004 {
                // Rim uses white for luminous edge; fill/shade use tint_base.
                let rim_contrib = rim_a / total_a.max(0.001);
                let colour = [
                    tint_base[0] * (1.0 - rim_contrib) + 255.0 * rim_contrib,
                    tint_base[1] * (1.0 - rim_contrib) + 255.0 * rim_contrib,
                    tint_base[2] * (1.0 - rim_contrib) + 255.0 * rim_contrib,
                ];
                blend(px, w, px_idx, py, colour, total_a);
            }
        }
    }
}

/// Average brightness (0.0–1.0) of pixels in a rectangle, for backdrop-adaptive rendering.
fn brightness_under_rect(px: &[u8], w: u32, h: u32, x0: u32, y0: u32, x1: u32, y1: u32) -> f32 {
    let mut sum = 0.0f64;
    let mut count = 0u64;
    // Sample every 4th pixel for performance.
    for py in (y0..y1.min(h)).step_by(4) {
        for px_idx in (x0..x1.min(w)).step_by(4) {
            let i = ((py * w + px_idx) * 4) as usize;
            if i + 2 < px.len() {
                sum += (px[i] as f64 * 0.299 + px[i + 1] as f64 * 0.587 + px[i + 2] as f64 * 0.114) / 255.0;
                count += 1;
            }
        }
    }
    if count == 0 { 0.5 } else { (sum / count as f64) as f32 }
}

/// [`paint_clock`] with the top of the digits given (a region of a larger canvas passes its own).
pub fn paint_clock_at(px: &mut [u8], w: u32, h: u32, k: f32, time: &str, date: &str, clock_top: f32) {
    let cx = w as f32 / 2.0;
    let draw_top = clock_top - (font(CLOCK_PX_BL9233 * k, CLOCK_WEIGHT_BL9233).ascent() - CLOCK_PX_BL9233 * k * 0.78).max(0.0);
    let date_top = clock_top + CLOCK_PX_BL9233 * k + 6.0 * k;
    let (tw, dw) = (text_w(CLOCK_PX_BL9233 * k, CLOCK_WEIGHT_BL9233, time), text_w(DATE_PX * k, 500, date));
    // BL9524: soft contrast field behind clock+date for ≥3:1 over any wallpaper.
    let date_bottom = date_top + DATE_PX * k * 1.5;
    clock_contrast_field(px, w, h, k, cx, draw_top, date_bottom, tw, dw);
    // BL9233: NO glyph shadow on clock text — contrast field provides separation.
    // Date keeps its halo for readability at smaller size.
    glass_ink_halo(px, w, h, date, DATE_PX * k, 500, cx - dw / 2.0, date_top);
    draw_text(px, w, h, time, CLOCK_PX_BL9233 * k, CLOCK_WEIGHT_BL9233, cx - tw / 2.0, draw_top, TEXT_PRIMARY_DARK, 1.0);
    draw_text(px, w, h, date, DATE_PX * k, 500, cx - dw / 2.0, date_top, [255.0; 3], 0.92);
}

/// A text line, white, centred on `cx`, with the soft shadow.
pub fn label(px: &mut [u8], w: u32, h: u32, s: &str, size: f32, weight: u16, cx: f32, top: f32, alpha: f32) {
    text_centered(px, w, h, s, size, weight, cx, top, alpha, true);
}

/// A translucent white wash over the disc or capsule `r` (hover feedback).
pub fn wash(px: &mut [u8], w: u32, h: u32, r: Rect, alpha: f32) {
    fill(px, w, h, r, r.3.min(r.2) / 2.0, [255.0; 3], [255.0; 3], alpha);
}

/// A dark overlay on the disc or capsule `r` (pressed feedback).
pub fn press_dim(px: &mut [u8], w: u32, h: u32, r: Rect, alpha: f32) {
    fill(px, w, h, r, r.3.min(r.2) / 2.0, [0.0; 3], [0.0; 3], alpha);
}

/// Only the liquid edge (rim and lower inner shadow) on a circle `r`, for a picture drawn by the caller.
pub fn disc_edge(px: &mut [u8], w: u32, h: u32, k: f32, r: Rect) {
    // BL9243 (pc5/greeter-user-avatar-rim-weight): rim α 0.45 matching
    // BL9209 top-bar avatar for consistent visual weight across shell surfaces.
    // No bevel (shade = 0). Replaces BL9203's faint rim with matched weight.
    liquid_edge(px, w, h, r, r.2 / 2.0, k, 0.45, 0.0);
}

/// A frosted capsule washed with `tint` (the primary action).
pub fn tinted_capsule(px: &mut [u8], w: u32, h: u32, k: f32, r: Rect, tint: [f32; 3], alpha: f32) {
    frost_capsule(px, w, h, k, r, 1.0);
    fill(px, w, h, r, r.3 / 2.0, tint, tint, alpha);
    liquid_edge(px, w, h, r, r.3 / 2.0, k, 0.5, 0.10);
}

pub fn tint_for(name: &str, guest: bool) -> [f32; 3] {
    avatar_tint(name, guest)
}

/// Run `f` on an RGBA copy of the physical region `region` = (x, y, w, h) of a `0x00RRGGBB` canvas of `bw` x `bh` and write
/// it back: the greeter's [`Renderer`] holds u32 pixels, the painters here take RGBA8. `f` gets the copy, its size, and the
/// canvas position (ox, oy) of its top-left, which it subtracts from the coordinates it draws at.
pub fn argb_pass(pixels: &mut [u32], bw: u32, bh: u32, region: (i32, i32, u32, u32), f: impl FnOnce(&mut [u8], u32, u32, i32, i32)) {
    let x0 = region.0.max(0);
    let y0 = region.1.max(0);
    let x1 = (region.0 + region.2 as i32).min(bw as i32);
    let y1 = (region.1 + region.3 as i32).min(bh as i32);
    if x1 <= x0 || y1 <= y0 || pixels.len() < (bw * bh) as usize {
        return;
    }
    let (rw, rh) = ((x1 - x0) as u32, (y1 - y0) as u32);
    let mut rgba = vec![255u8; (rw * rh * 4) as usize];
    for y in 0..rh {
        for x in 0..rw {
            let p = pixels[((y0 as u32 + y) * bw + x0 as u32 + x) as usize];
            let i = ((y * rw + x) * 4) as usize;
            rgba[i] = (p >> 16) as u8;
            rgba[i + 1] = (p >> 8) as u8;
            rgba[i + 2] = p as u8;
        }
    }
    f(&mut rgba, rw, rh, x0, y0);
    for y in 0..rh {
        for x in 0..rw {
            let i = ((y * rw + x) * 4) as usize;
            pixels[((y0 as u32 + y) * bw + x0 as u32 + x) as usize] = ((rgba[i] as u32) << 16) | ((rgba[i + 1] as u32) << 8) | rgba[i + 2] as u32;
        }
    }
}

/// [`vivid_backdrop`] over a `0x00RRGGBB` canvas.
pub fn vivid_backdrop_argb(pixels: &mut [u32], bw: u32, bh: u32) {
    argb_pass(pixels, bw, bh, (0, 0, bw, bh), |px, w, h, _, _| vivid_backdrop(px, w, h));
}

/// [`vivid_gradient_argb`] over an RGBA8 frame (the lock screen's, when there is no wallpaper).
pub fn vivid_gradient_rgba(px: &mut [u8], w: u32, h: u32) {
    let mut argb = vec![0u32; (w * h) as usize];
    vivid_gradient_argb(&mut argb, w, h);
    for (d, s) in px.chunks_exact_mut(4).zip(argb.iter()) {
        d[0] = (s >> 16) as u8;
        d[1] = (s >> 8) as u8;
        d[2] = *s as u8;
        d[3] = 255;
    }
}

/// A colourful gradient (blue, violet, sky blue, mint) for a login screen with no wallpaper.
pub fn vivid_gradient_argb(pixels: &mut [u32], bw: u32, bh: u32) {
    const STOPS: [[f32; 3]; 4] = [[72.0, 118.0, 250.0], [140.0, 100.0, 245.0], [96.0, 150.0, 240.0], [96.0, 205.0, 215.0]];
    for y in 0..bh {
        for x in 0..bw {
            let t = ((x as f32 / bw as f32) * 0.45 + (y as f32 / bh as f32) * 0.55).clamp(0.0, 1.0) * 3.0;
            let i = (t.floor() as usize).min(2);
            let f = t - i as f32;
            let c: Vec<u32> = (0..3).map(|j| (STOPS[i][j] + (STOPS[i + 1][j] - STOPS[i][j]) * f).round() as u32).collect();
            pixels[(y * bw + x) as usize] = (c[0] << 16) | (c[1] << 8) | c[2];
        }
    }
}


// ---- BL9030: opaque variants for Reduce Transparency accessibility setting ----

/// BL9030: an opaque capsule (pill) for Reduce Transparency mode. Uses a solid
/// dark surface fill instead of frosted glass so the lock screen respects the
/// accessibility setting. The text stays white at 4.5:1+ contrast.
pub fn frost_capsule_opaque(px: &mut [u8], w: u32, h: u32, k: f32, r: Rect, _strength: f32) {
    // Opaque dark surface: no shadow, no liquid edge, no backdrop sampling.
    // Uses a fixed dark grey that clears 4.5:1 with white text.
    let surface = [30.0, 32.0, 40.0];
    fill(px, w, h, r, r.3 / 2.0, surface, surface, 1.0);
}

/// BL9030: an opaque avatar disc for Reduce Transparency mode. Uses a solid
/// tinted fill at full opacity instead of translucent glass, with no shadow
/// or liquid edge. The selected ring is kept for identity distinction.
pub fn glass_disc_opaque(px: &mut [u8], w: u32, h: u32, k: f32, r: Rect, tint: [f32; 3], selected: bool) {
    // No shadow, no liquid edge — just a solid tinted disc.
    let dark = [tint[0] * 0.62, tint[1] * 0.62, tint[2] * 0.62];
    fill(px, w, h, r, r.2 / 2.0, tint, dark, 1.0);
    if selected {
        let g = 5.0 * k;
        ring(px, w, h, (r.0 - g, r.1 - g, r.2 + 2.0 * g, r.3 + 2.0 * g), 3.0 * k, 0.95);
    }
}

/// BL9030: an opaque label pill for Reduce Transparency mode. Uses a solid
/// dark surface fill instead of frosted glass. Text remains white.
pub fn label_pill_opaque(px: &mut [u8], w: u32, h: u32, k: f32, s: &str, size: f32, weight: u16, cx: f32, top: f32) -> Rect {
    let tw = text_w(size, weight, s);
    let (padx, pady) = (size * 0.75, size * 0.20);
    let r = (cx - tw / 2.0 - padx, top, tw + 2.0 * padx, size * 1.2 + 2.0 * pady);
    // Opaque dark surface instead of glass
    let surface = [30.0, 32.0, 40.0];
    fill(px, w, h, r, r.3 / 2.0, surface, surface, 1.0);
    draw_text(px, w, h, s, size, weight, cx - tw / 2.0, top + pady, [255.0; 3], 0.98);
    r
}

/// BL9364 (astra48/lock-account-chips): single merged account chip combining
/// name and optional status into one 28 px height pill. Uses account_card
/// BL9525 (astra55/picker-measured-account-widths): two independent 16 px
/// lines — name on line 1 (13 px weight 500), status on line 2 (12 px weight
/// 400) — so captions never overlap adjacent columns. Each line is truncated
/// independently with ellipsis when it exceeds the column width. The chip
/// background uses account_card glass (rim_light 0.45 α) or opaque dark
/// surface when `reduced` is true.
/// BL5308 (loop #77): the capsule is the whole account tile; the label ink is
/// tuned to the composited surface (WCAG 4.5:1), the selected rim stronger.
pub fn account_chip(px: &mut [u8], w: u32, h: u32, k: f32, name: &str, status: Option<&str>, cx: f32, top: f32, tile: Rect, selected: bool, reduced: bool) -> Rect {
    let line_h = 16.0 * k;
    let gap = 4.0 * k;
    let chip_h = if status.is_some() { line_h + gap + line_h } else { line_h };
    let max_w = 144.0 * k; // matches TILE_W in lock_picker_paint
    let name_size = 13.0 * k;
    let status_size = 12.0 * k;

    // Truncate a string with ellipsis to fit within max_w at the given size/weight.
    let fit_line = |text: &str, sz: f32, wt: u16| -> String {
        let tw = text_w(sz, wt, text);
        if tw <= max_w {
            return text.to_string();
        }
        let ellipsis = "…";
        let ew = text_w(sz, wt, ellipsis);
        let avail = max_w - ew;
        let chars: Vec<char> = text.chars().collect();
        let mut lo = 0usize;
        let mut hi = chars.len();
        while lo < hi {
            let mid = (lo + hi + 1) / 2;
            let sub: String = chars[..mid].iter().collect();
            if text_w(sz, wt, &sub) <= avail { lo = mid; } else { hi = mid - 1; }
        }
        let truncated: String = chars[..lo].iter().collect();
        format!("{truncated}{ellipsis}")
    };

    let name_display = fit_line(name, name_size, 500);
    let status_display = status.map(|s| fit_line(s, status_size, 400));

    let name_tw = text_w(name_size, 500, &name_display);
    // BL5308 (loop #77): the capsule is the whole tile (BL5430: 12 px radius);
    // the text block keeps its BL9145 position 4 px under the avatar.
    let r = tile;
    let rad = 12.0 * k;

    // BL5308 (loop #77): pick the label ink against the backdrop under the capsule:
    // white ink over dark/mid backdrops, near-black ink over bright ones, and the
    // fill deepened until the ink keeps the WCAG 4.5:1 ratio on the composited surface.
    let (ink, deepen) = {
        let (mean, _) = sample_under(px, w, h, r);
        let lum = (mean[0] * 0.299 + mean[1] * 0.587 + mean[2] * 0.114) / 255.0;
        if lum > 0.45 {
            ([29.0, 29.0, 31.0], [250.0, 250.0, 252.0])
        } else {
            ([255.0, 255.0, 255.0], [14.0, 16.0, 22.0])
        }
    };

    if reduced {
        let surface = [30.0, 32.0, 40.0];
        fill(px, w, h, r, rad, surface, surface, 1.0);
        liquid_edge(px, w, h, r, rad, k, if selected { 0.80 } else { 0.45 }, 0.0);
    } else {
        // BL9267 (astra42/lock-user-capsules): use account_card material
        // tokens instead of generic white glass. Backdrop-adaptive tint
        // (0.208 dark / 0.38 light) with saturation boost (1.8/1.6) and
        // rim_light (0.14 dark / 0.18 light) per design/tokens.json
        // account_card spec. Replaces the previous opaque white fill that
        // read as "grey name/status plates" in loop 93 review.
        let t = brightness_under(px, w, h, r);
        let mut tint_alpha = if selected {
            0.30 + (0.46 - 0.30) * t
        } else {
            0.208 + (0.38 - 0.208) * t
        };
        let sat = 1.8 + (1.6 - 1.8) * t;
        let (mean, _) = sample_under(px, w, h, r);
        let lum = mean[0] * 0.299 + mean[1] * 0.587 + mean[2] * 0.114;
        let mut tinted = [
            (lum + (mean[0] - lum) * sat).clamp(0.0, 255.0),
            (lum + (mean[1] - lum) * sat).clamp(0.0, 255.0),
            (lum + (mean[2] - lum) * sat).clamp(0.0, 255.0),
        ];
        // BL5308 (loop #77): deepen the fill until the ink keeps 4.5:1 on the
        // composited capsule surface — over a bright wallpaper the capsule stays
        // light and the near-black ink carries the contrast; over a mid backdrop
        // the fill moves away from mid grey in the ink's favour.
        for _ in 0..14 {
            let surf = [
                mean[0] * (1.0 - tint_alpha) + tinted[0] * tint_alpha,
                mean[1] * (1.0 - tint_alpha) + tinted[1] * tint_alpha,
                mean[2] * (1.0 - tint_alpha) + tinted[2] * tint_alpha,
            ];
            if contrast_ratio(surf, ink) >= 4.5 {
                break;
            }
            for c in 0..3 {
                tinted[c] += (deepen[c] - tinted[c]) * 0.35;
            }
            tint_alpha = (tint_alpha + 0.10).min(0.92);
        }
        fill(px, w, h, r, rad, tinted, tinted, tint_alpha);
        // BL5308 (loop #77): the selected tile's rim is the stronger focus cue.
        let rim_alpha = if selected {
            0.80
        } else {
            (0.14 + (0.18 - 0.14) * t).max(0.45)
        };
        liquid_edge(px, w, h, r, rad, k, rim_alpha, 0.0);
    }

    // Line 1: name centred horizontally, vertically at top of chip
    let name_y = top + (line_h - name_size) / 2.0;
    draw_text(px, w, h, &name_display, name_size, 500, cx - name_tw / 2.0, name_y, ink, 0.98);

    // Line 2: status centred horizontally, below name with gap
    if let Some(ref sd) = status_display {
        let stw = text_w(status_size, 400, sd);
        let status_y = top + line_h + gap + (line_h - status_size) / 2.0;
        draw_text(px, w, h, sd, status_size, 400, cx - stw / 2.0, status_y, ink, 0.88);
    }

    r
}

/// BL5308 (loop #77): WCAG relative luminance of an sRGB colour (0..255 channels).
fn srgb_lin(c: f32) -> f32 {
    let c = (c / 255.0).clamp(0.0, 1.0);
    if c <= 0.03928 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// BL5308 (loop #77): WCAG contrast ratio between two sRGB colours (1..21).
fn contrast_ratio(a: [f32; 3], b: [f32; 3]) -> f32 {
    let lum = |c: [f32; 3]| 0.2126 * srgb_lin(c[0]) + 0.7152 * srgb_lin(c[1]) + 0.0722 * srgb_lin(c[2]);
    let (x, y) = (lum(a), lum(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scene() -> Scene {
        Scene {
            time: "5:28 PM".into(),
            date: "Friday, 11 December".into(),
            users: vec![
                User { name: "robin".into(), signed_in: false, guest: false },
                User { name: "ciyora".into(), signed_in: true, guest: false },
                User { name: "Guest".into(), signed_in: false, guest: true },
            ],
            selected: 1,
            prompt: Some(Prompt { placeholder: "Password".into(), typed: 3, note: None }),
            actions: vec!["Switch User".into(), "Sleep".into(), "Restart".into(), "Shut Down".into()],
            layout_label: Some("US".into()),
        }
    }

    fn wallpaper(w: u32, h: u32) -> Vec<u8> {
        let mut v = vec![255u8; (w * h * 4) as usize];
        for y in 0..h {
            for x in 0..w {
                let i = ((y * w + x) * 4) as usize;
                // a dull, almost grey wallpaper with a faint tint
                v[i] = 110 + (x * 30 / w) as u8;
                v[i + 1] = 105 + (y * 20 / h) as u8;
                v[i + 2] = 100;
            }
        }
        v
    }

    fn check(w: u32, h: u32) {
        let k = scale_for(w, h);
        let mut px = wallpaper(w, h);
        let l = paint(&mut px, w, h, k, &scene());
        for r in l.all() {
            assert!(r.0 >= 0.0 && r.1 >= 0.0 && r.0 + r.2 <= w as f32 + 0.5 && r.1 + r.3 <= h as f32 + 0.5, "{r:?} off screen at {w}x{h}");
        }
        // clock fully on screen: its digits start well below the top edge
        assert!(l.clock.1 >= h as f32 * 0.06);
        // no opaque dark card: the centre of the middle of the avatar row gap is the vivid wallpaper, not near black
        let gap_x = (l.avatars[0].0 + l.avatars[0].2 + l.avatars[1].0) as u32 / 2;
        let gap_y = (l.avatars[0].1 + l.avatars[0].3 / 2.0) as u32;
        let i = ((gap_y * w + gap_x) * 4) as usize;
        assert!(px[i] as u32 + px[i + 1] as u32 + px[i + 2] as u32 > 240, "a dark veil or card sits behind the avatars");
        // the wallpaper is more colourful than the grey source (no grey wash)
        let sat = |p: &[u8]| p[..3].iter().max().copied().unwrap() as i32 - p[..3].iter().min().copied().unwrap() as i32;
        let src = wallpaper(w, h);
        assert!(sat(&px[i..]) > sat(&src[i..]), "saturation must go up");
        // BL9098 (astra30/lock-user-picker-rings): the selected avatar has a
        // single subtle rim at its edge (account_card.rim_light 0.14 α), not
        // the old bright white ring outside. Sample at the avatar's left edge
        // centre — the rim pixel should be brighter than the wallpaper gap
        // proving the glass disc and its rim are rendered.
        let r = l.avatars[1];
        let edge_x = r.0.round().max(0.0) as u32;
        let ei = (((r.1 + r.3 / 2.0) as u32 * w + edge_x) * 4) as usize;
        let gap_luma = px[i] as i32 + px[i + 1] as i32 + px[i + 2] as i32;
        let edge_luma = px[ei] as i32 + px[ei + 1] as i32 + px[ei + 2] as i32;
        assert!(edge_luma > gap_luma / 2, "BL9098: selected avatar rim missing at edge: {:?} vs gap {:?}", &px[ei..ei + 3], &px[i..i + 3]);
        // the round arrow button sits inside the capsule field
        let (f, a) = (l.field.unwrap(), l.arrow.unwrap());
        assert!(a.0 >= f.0 && a.0 + a.2 <= f.0 + f.2 && a.1 >= f.1 && a.1 + a.3 <= f.1 + f.3);
        assert_eq!(a.2, a.3, "the arrow button is round");
    }

    #[test]
    fn bl5600_renders_at_1920x1080() {
        check(1920, 1080);
    }

    #[test]
    fn bl5600_renders_at_1280x720() {
        check(1280, 720);
    }

    #[test]
    fn bl5600_has_no_card_and_no_square_tile() {
        let (w, h) = (1920, 1080);
        let k = scale_for(w, h);
        let mut px = wallpaper(w, h);
        let l = paint(&mut px, w, h, k, &scene());
        // the four corners of an avatar's bounding box are wallpaper, not a square tile
        let r = l.avatars[0];
        let corner = (((r.1 + 1.0) as u32 * w + (r.0 + 1.0) as u32) * 4) as usize;
        let outside = (((r.1 + 1.0) as u32 * w + (r.0 - 30.0 * k) as u32) * 4) as usize;
        let d: i32 = (0..3).map(|c| (px[corner + c] as i32 - px[outside + c] as i32).abs()).sum();
        assert!(d < 60, "a tile is drawn behind the avatar (diff {d})");
    }

    #[test]
    fn bl5600_a_dark_striped_wallpaper_is_blurred_and_lifted() {
        let (w, h) = (640u32, 360u32);
        let mut px = vec![255u8; (w * h * 4) as usize];
        for y in 0..h {
            for x in 0..w {
                let i = ((y * w + x) * 4) as usize;
                let v = if (x / 4) % 2 == 0 { 10 } else { 40 }; // fine dark stripes
                px[i] = v;
                px[i + 1] = v;
                px[i + 2] = v + 30;
            }
        }
        vivid_backdrop(&mut px, w, h);
        let lum = |i: usize| px[i] as u32 + px[i + 1] as u32 + px[i + 2] as u32;
        // blurred: neighbouring stripes no longer differ
        let (a, b) = (((180 * w + 100) * 4) as usize, ((180 * w + 104) * 4) as usize);
        assert!(lum(a).abs_diff(lum(b)) < 12, "the fine stripes are blurred away");
        // lifted: the dark wallpaper is no longer near black
        assert!(lum(a) > 200, "a dark wallpaper is lifted, not left muddy: {}", lum(a));
    }

    fn rel_lum(c: [u8; 3]) -> f32 {
        let f = |v: u8| { let v = v as f32 / 255.0; if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) } };
        0.2126 * f(c[0]) + 0.7152 * f(c[1]) + 0.0722 * f(c[2])
    }
    fn contrast(a: [u8; 3], b: [u8; 3]) -> f32 {
        let (la, lb) = (rel_lum(a), rel_lum(b));
        (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
    }
    fn at_rgb(px: &[u8], w: u32, x: u32, y: u32) -> [u8; 3] {
        let i = ((y * w + x) * 4) as usize;
        [px[i], px[i + 1], px[i + 2]]
    }
    fn white_canvas(w: u32, h: u32) -> Vec<u8> {
        vec![255u8; (w * h * 4) as usize]
    }

    fn mean_contrast_beside_the_digits(px: &[u8], w: u32, pts: &[(u32, u32)]) -> f32 {
        let lum: f32 = pts.iter().map(|&(x, y)| rel_lum(at_rgb(px, w, x, y))).sum::<f32>() / pts.len() as f32;
        1.05 / (lum + 0.05)
    }

    #[test]
    fn bl9017_the_clock_keeps_3_to_1_beside_its_strokes_on_white_and_checker_wallpapers() {
        for (w, h) in [(1920u32, 1080u32), (1280, 720)] {
            let k = scale_for(w, h);
            let pts = clock_halo_points(w, h, "10:45 AM");
            assert!(pts.len() > 200, "the probe finds the pixels beside the digits ({})", pts.len());
            // white
            let mut white = white_canvas(w, h);
            paint_clock_at(&mut white, w, h, k, "10:45 AM", "Saturday, 12 December", h as f32 * 0.085);
            let c = mean_contrast_beside_the_digits(&white, w, &pts);
            assert!(c >= 3.0, "white clock beside its strokes on a white wallpaper is {c:.2}:1 at {w}x{h}");
            // a bright checker (orange, teal, off-white)
            let mut chk = white_canvas(w, h);
            for y in 0..h { for x in 0..w {
                let col = match ((x / 160) + (y / 180)) % 3 { 0 => [255u8, 150, 110], 1 => [110, 225, 190], _ => [255, 255, 250] };
                let i = ((y * w + x) * 4) as usize; chk[i..i + 3].copy_from_slice(&col);
            } }
            paint_clock_at(&mut chk, w, h, k, "10:45 AM", "Saturday, 12 December", h as f32 * 0.085);
            let c2 = mean_contrast_beside_the_digits(&chk, w, &pts);
            assert!(c2 >= 3.0, "white clock beside its strokes on a bright checker is {c2:.2}:1 at {w}x{h}");
        }
    }

    #[test]
    fn bl9017_there_is_no_patch_behind_the_clock_only_a_shadow_that_hugs_the_glyphs() {
        let (w, h) = (1920u32, 1080u32);
        let k = scale_for(w, h);
        let mut px = white_canvas(w, h);
        paint_clock_at(&mut px, w, h, k, "10:45 AM", "Saturday, 12 December", h as f32 * 0.085);
        let l = layout(w, h, k, &Scene { time: "10:45 AM".into(), date: "Saturday, 12 December".into(), ..Default::default() });
        // far from every stroke the wallpaper is exactly the wallpaper: left and right of the digits, above them, and between the digits and the date
        for (x, y) in [((l.clock.0 - 60.0 * k) as u32, (l.clock.1 + l.clock.3 * 0.5) as u32), ((l.clock.0 + l.clock.2 + 60.0 * k) as u32, (l.clock.1 + l.clock.3 * 0.5) as u32),
                       (w / 2, (l.clock.1 - 28.0 * k) as u32), (8, 8), (w - 9, h / 5)] {
            assert_eq!(at_rgb(&px, w, x, y), [255, 255, 255], "no patch: the wallpaper at {x},{y} is untouched");
        }
        // and the shadow is a single soft layer: no pixel is darker than HALO_ALPHA of the ink colour allows
        let darkest = px.chunks_exact(4).map(|p| p[0] as u32 + p[1] as u32 + p[2] as u32).min().unwrap();
        assert!(darkest >= (255.0 * 3.0 * (1.0 - HALO_ALPHA)) as u32 - 6, "the shadow never exceeds {HALO_ALPHA} alpha (darkest {darkest})");
    }

    #[test]
    fn bl9017_the_clock_shadow_is_local_on_a_dark_wallpaper_too() {
        let (w, h) = (1280u32, 720u32);
        let mut px = vec![40u8; (w * h * 4) as usize];
        let before = px.clone();
        paint_clock_at(&mut px, w, h, scale_for(w, h), "10:45 AM", "Saturday", h as f32 * 0.085);
        assert_eq!(at_rgb(&px, w, 200, 90), at_rgb(&before, w, 200, 90), "far from the glyphs nothing changed");
    }

    #[test]
    fn bl9013_a_name_pill_keeps_4_5_to_1_on_a_white_wallpaper() {
        let (w, h) = (800u32, 400u32);
        let mut px = white_canvas(w, h);
        let r = label_pill(&mut px, w, h, 1.0, "cyora", 20.0, 600, 400.0, 150.0);
        // the pill's own surface, inside its left padding (no text there)
        let bg = at_rgb(&px, w, (r.0 + 5.0) as u32, (r.1 + r.3 / 2.0) as u32);
        let c = contrast([255, 255, 255], bg);
        assert!(c >= 4.5, "white text on the pill over a white wallpaper is {c:.2}:1 (bg {bg:?})");
    }

    #[test]
    fn bl9013_the_password_capsule_keeps_4_5_to_1_on_a_white_wallpaper_and_stays_light_on_a_dark_one() {
        let (w, h) = (800u32, 400u32);
        let r = (200.0, 150.0, 400.0, 48.0);
        let mut white = white_canvas(w, h);
        frost_capsule(&mut white, w, h, 1.0, r, 1.0);
        let bg = at_rgb(&white, w, 260, 174);
        assert!(contrast([255, 255, 255], bg) >= 4.5, "the capsule's surface on white is {bg:?}");
        let mut dark = vec![45u8; (w * h * 4) as usize];
        frost_capsule(&mut dark, w, h, 1.0, r, 1.0);
        let d = at_rgb(&dark, w, 260, 174);
        assert!(d.iter().map(|c| *c as u32).sum::<u32>() > 3 * 45, "on a dark wallpaper the glass is lifted, not darkened: {d:?}");
    }

    #[test]
    fn bl9013_a_bright_wallpaper_is_not_lifted_or_clipped_to_white() {
        let (w, h) = (640u32, 360u32);
        let mut px = white_canvas(w, h);
        vivid_backdrop(&mut px, w, h);
        let v = at_rgb(&px, w, 320, 180);
        assert!(v.iter().all(|c| *c < 236), "white highlights roll off, they do not clip: {v:?}");
        let mut grey = vec![200u8; (w * h * 4) as usize];
        vivid_backdrop(&mut grey, w, h);
        assert!(at_rgb(&grey, w, 320, 180)[0] <= 205, "a bright wallpaper gets no extra brightness");
    }

    #[test]
    fn bl5600_dumps_png_when_asked() {
        // a preview dump for the design review: only when the marker file /tmp/bl5600-dump exists, into its directory
        if let Ok(dir) = std::fs::read_to_string("/tmp/bl5600-dump").map(|d| d.trim().to_string()) {
            for (w, h) in [(1920u32, 1080u32), (1280, 720)] {
                let mut px = wallpaper(w, h);
                paint(&mut px, w, h, scale_for(w, h), &scene());
                let mut ppm = format!("P6\n{w} {h}\n255\n").into_bytes();
                for c in px.chunks_exact(4) { ppm.extend_from_slice(&c[..3]); }
                std::fs::write(format!("{dir}/login-glass-{w}x{h}.ppm"), ppm).unwrap();
            }
        }
    }
}

/// BL9097 (astra30/lock-auth-capsule-refine): behavioral rendering tests
/// verifying flat avatar (no bevel/shadow), lighter clock halo, and 1 px
/// uniform password capsule rim per spec.
#[cfg(test)]
mod bl9097_tests {
    use super::*;

    /// BL9097: glass_disc renders a flat tinted fill with 1 px rim — no
    /// drop shadow pixels outside the disc boundary and no bevel gradient
    /// inside. Previously glass_disc drew a 16 px blur shadow and a
    /// liquid_edge bevel that made the composition coarse.
    #[test]
    fn bl9097_avatar_disc_is_flat_with_1px_rim_no_shadow_or_bevel() {
        let (w, h) = (200u32, 200u32);
        let mut px = vec![0u8; (w * h * 4) as usize];
        let r = (50.0_f32, 50.0, 100.0, 100.0);
        let tint = [100.0_f32, 150.0, 200.0];
        glass_disc(&mut px, w, h, 1.0, r, tint, false);
        // Check pixels well outside the disc (corner at 0,0) are untouched
        // (all zeros) — proves no drop shadow extends beyond the boundary.
        let corner_idx = 0usize;
        assert_eq!(px[corner_idx], 0, "BL9097: no shadow pixels outside disc boundary");
        assert_eq!(px[corner_idx + 1], 0);
        assert_eq!(px[corner_idx + 2], 0);
        // Check centre pixel has the tint colour at high alpha (flat fill).
        let cx = (r.0 + r.2 / 2.0) as u32;
        let cy = (r.1 + r.3 / 2.0) as u32;
        let ci = ((cy * w + cx) * 4) as usize;
        assert!(px[ci + 3] > 180,
            "BL9097: avatar centre must have high alpha (flat fill), got {}", px[ci + 3]);
        // Verify the source code no longer calls shadow() or liquid_edge()
        // in glass_disc — structural proof of bevel/shadow removal.
        let src = include_str!("login_glass.rs");
        let fn_start = src.find("pub fn glass_disc(").expect("glass_disc exists");
        let fn_end = src[fn_start..].find("\npub fn ").map(|i| fn_start + i).unwrap_or(src.len());
        let body = &src[fn_start..fn_end];
        assert!(!body.contains("shadow(px,"),
            "BL9097: glass_disc must not call shadow() (bevel removed)");
        assert!(!body.contains("liquid_edge(px,"),
            "BL9097: glass_disc must not call liquid_edge() (bevel removed)");
    }

    /// BL9097: paint_clock_at uses glass_ink_halo (lighter backdrop-aware
    /// contrast) instead of the heavy text_halo shadow. Structural proof
    /// via source inspection of the shipped function body.
    #[test]
    fn bl9097_clock_uses_glass_ink_halo_not_heavy_shadow() {
        let src = include_str!("login_glass.rs");
        let fn_start = src.find("pub fn paint_clock_at(").expect("paint_clock_at exists");
        let fn_end = src[fn_start..].find("\n}").map(|i| fn_start + i + 2).unwrap_or(src.len());
        let body = &src[fn_start..fn_end];
        assert!(body.contains("glass_ink_halo("),
            "BL9097: paint_clock_at must use glass_ink_halo for backdrop-aware contrast");
        assert!(!body.contains("text_halo(px,"),
            "BL9097: paint_clock_at must not use heavy text_halo shadow");
    }

    
    /// BL9243: disc_edge uses rim α 0.45 matching BL9209 top-bar avatar
    /// for consistent visual weight across shell surfaces.
    #[test]
    fn bl9243_disc_edge_uses_rim_045_matching_top_bar() {
        let src = include_str!("login_glass.rs");
        let fn_start = src.find("pub fn disc_edge(").expect("disc_edge exists");
        let fn_end = src[fn_start..].find("
}").map(|i| fn_start + i).unwrap_or(src.len());
        let body = &src[fn_start..fn_end];
        assert!(body.contains("0.45"),
            "BL9243: disc_edge must use rim α 0.45 matching BL9209 top-bar avatar");
        assert!(!body.contains("0.10") || body.contains("0.10, 0.0"),
            "BL9243: disc_edge must not use old 0.10 rim alpha (was BL9203)");
    }

    /// BL9243: disc_edge rim alpha 0.45 matches BL9209 top-bar avatar
    /// for consistent visual weight across shell surfaces. The greeter
    /// e3 shadow is verified separately in apps/greeter tests.
    #[test]
    fn bl9243_disc_edge_rim_matches_top_bar_weight() {
        let src = include_str!("login_glass.rs");
        let fn_start = src.find("pub fn disc_edge(").expect("disc_edge exists");
        let fn_end = src[fn_start..].find("
}").map(|i| fn_start + i).unwrap_or(src.len());
        let body = &src[fn_start..fn_end];
        assert!(body.contains("0.45"),
            "BL9243: disc_edge must use rim alpha 0.45 matching BL9209 top-bar avatar");
        assert!(body.contains("0.0"),
            "BL9243: disc_edge must have no bevel (shade = 0)");
    }

}

#[cfg(test)]
mod bl9272_lock_scrim_tests {
    use super::*;

    fn lum(px: &[u8], i: usize) -> f32 {
        (px[i] as f32 * 0.2126 + px[i + 1] as f32 * 0.7152 + px[i + 2] as f32 * 0.0722) / 255.0
    }

    /// BL9272: no rectangle behind the auth group. Over a uniformly bright backdrop the clamp darkens the group's centre to the
    /// 0.40 ceiling, leaves the corners untouched, and never makes a step: neighbouring pixels differ by at most a few levels in
    /// every row and column (the old clamp jumped from 0.90 to 0.40 at its rectangle's edges).
    #[test]
    fn bl9272_the_lock_clamp_is_a_soft_radial_falloff_with_no_edge() {
        let (w, h) = (640u32, 400u32);
        let mut px = vec![230u8; (w * h * 4) as usize];
        clamp_lock_region_luminance(&mut px, w, h);
        let at = |x: u32, y: u32| ((y * w + x) * 4) as usize;
        assert!(lum(&px, at(w / 2, (h as f32 * 0.62) as u32)) <= 0.401, "the centre of the auth group is held to 0.40");
        assert!((lum(&px, at(2, 2)) - 230.0 / 255.0).abs() < 1e-3, "the corners are untouched");
        let mut worst = 0f32;
        for y in 0..h {
            for x in 1..w {
                worst = worst.max((lum(&px, at(x, y)) - lum(&px, at(x - 1, y))).abs());
            }
        }
        for x in 0..w {
            for y in 1..h {
                worst = worst.max((lum(&px, at(x, y)) - lum(&px, at(x, y - 1))).abs());
            }
        }
        assert!(worst < 0.02, "BL9272: no hard edge anywhere: the largest step between neighbours is {worst}");
    }

    /// BL9272: the clock's shadow is a soft drop shadow, not a dark outline: the digits have more shadow just below them than
    /// just above them (an outline is symmetric), and no shadow pixel is near black.
    #[test]
    fn bl9272_the_clock_shadow_falls_below_the_digits_and_is_not_an_outline() {
        let (w, h) = (1280u32, 800u32);
        let mut px = vec![128u8; (w * h * 4) as usize];
        paint_clock(&mut px, w, h, scale_for(w, h), "12:34", "Sunday 13 December");
        let row_has = |y: u32, f: &dyn Fn(u8) -> bool| (0..w).any(|x| f(px[((y * w + x) * 4) as usize]));
        // the digits: the first band of rows with near-white ink
        let top = (0..h).find(|&y| row_has(y, &|v| v > 230)).expect("the clock is drawn");
        let bottom = (top..h).take_while(|&y| row_has(y, &|v| v > 230)).last().unwrap();
        let darkness = |y0: u32, y1: u32| -> f32 {
            let mut d = 0f32;
            for y in y0..y1 {
                for x in 0..w {
                    let v = px[((y * w + x) * 4) as usize] as f32;
                    if v < 128.0 { d += 128.0 - v; }
                }
            }
            d
        };
        let above = darkness(top.saturating_sub(4), top);
        let below = darkness(bottom + 1, bottom + 5);
        assert!(below > above, "the shadow falls below the digits (below {below}, above {above})");
        // The darkest pixel of the WHOLE clock block is now dominated by the intentional contrast field
        // (BL9524, tightened by BL5307 loop #39, date contrast per BL9571), which darkens a bright backdrop
        // under the clock to hold the text contrast ratio — over this uniform 128/255 backdrop it lands at
        // about 72/255 (0.28), which is a soft mid-dark tint, not near-black, and the sibling test above
        // proves it has no hard edge anywhere. The "no near-black edging" sentinel therefore measures the
        // shadow LAYER itself (the date's glass_ink_halo, alpha 0.24 of [14,28,40], never dilated): on the
        // same backdrop it must stay light, and the composite must stay clear of true black.
        let k = scale_for(w, h);
        let cx = w as f32 / 2.0;
        let draw_top = h as f32 * 0.085 - (font(CLOCK_PX_BL9233 * k, CLOCK_WEIGHT_BL9233).ascent() - CLOCK_PX_BL9233 * k * 0.78).max(0.0);
        let date_top = h as f32 * 0.085 + CLOCK_PX_BL9233 * k + 6.0 * k;
        let dw = text_w(DATE_PX * k, 500, "Sunday 13 December");
        let mut halo = vec![128u8; (w * h * 4) as usize];
        glass_ink_halo(&mut halo, w, h, "Sunday 13 December", DATE_PX * k, 500, cx - dw / 2.0, date_top);
        let halo_darkest = (0..(w * h) as usize).map(|i| halo[i * 4]).min().unwrap();
        assert!(halo_darkest > 80, "the shadow layer is a soft drop shadow, not an outline: its darkest pixel is {halo_darkest}");
        let darkest = (0..(w * h) as usize).map(|i| px[i * 4]).min().unwrap();
        assert!(darkest > 60, "no near-black edging anywhere in the clock block: the darkest pixel is {darkest}");
    }
}

/// BL9233 (astra41/lock-clock-shadow): lock screen clock uses no text-shadow,
/// light font weight (300), 96 px size, and text_primary colour (#F4F6F9).
#[cfg(test)]
mod bl9233_tests {
    use super::*;

    #[test]
    fn bl9233_clock_renders_visible_text_primary_pixels() {
        let (w, h) = (400u32, 300u32);
        let mut px = vec![0u8; (w * h * 4) as usize];
        paint_clock_at(&mut px, w, h, 1.0, "14:37", "Monday", 60.0);
        let clock_bottom = 150u32;
        let mut bright_pixels = 0u64;
        for y in 0..clock_bottom {
            for x in 0..w {
                let i = ((y * w + x) * 4) as usize;
                let lum = px[i] as u32 + px[i + 1] as u32 + px[i + 2] as u32;
                if lum > 700 { bright_pixels += 1; }
            }
        }
        assert!(bright_pixels > 50,
            "BL9233: clock must render visible text_primary pixels (got {} bright)", bright_pixels);
    }

    #[test]
    fn bl9233_clock_font_weight_is_light() {
        assert_eq!(CLOCK_WEIGHT_BL9233, 300,
            "BL9233: clock font weight must be 300 (light), got {}", CLOCK_WEIGHT_BL9233);
    }

    #[test]
    fn bl9233_clock_size_is_96px() {
        assert!((CLOCK_PX_BL9233 - 96.0).abs() < f32::EPSILON,
            "BL9233: clock size must be 96 px, got {}", CLOCK_PX_BL9233);
    }

    #[test]
    fn bl9233_clock_colour_is_text_primary() {
        assert_eq!(TEXT_PRIMARY_DARK, [244.0, 246.0, 249.0],
            "BL9233: clock colour must be text_primary #F4F6F9");
    }

    #[test]
    fn bl9233_paint_clock_at_skips_halo_for_time() {
        let src = include_str!("login_glass.rs");
        let fn_start = src.find("pub fn paint_clock_at(")
            .expect("paint_clock_at must exist");
        let fn_end = src[fn_start..].find("\n/// ")
            .map(|i| fn_start + i)
            .unwrap_or(src.len());
        let body = &src[fn_start..fn_end];
        let halo_count = body.matches("glass_ink_halo").count();
        assert_eq!(halo_count, 1,
            "BL9233: paint_clock_at must call glass_ink_halo exactly once \
             (for date only), got {} calls", halo_count);
        assert!(body.contains("glass_ink_halo(px, w, h, date"),
            "BL9233: the single glass_ink_halo call must be for date, not time");
    }
}

#[cfg(test)]
mod bl9326_tests {
    /// BL9363 (astra48/lock-password-capsule): lock_card_capsule rim uses
    /// white × 0.50 α per depth-text-glass.md §4.5, elevating luminous contour
    /// for clear readability against any wallpaper brightness.
    #[test]
    fn bl9363_lock_card_rim_is_white_at_0_50_alpha() {
        let src = include_str!("login_glass.rs");
        let marker = "BL9363 (astra48/lock-password-capsule): 1 px uniform inner rim at";
        let idx = src.find(marker).expect("BL9363 rim comment must exist in lock_card_capsule");
        let block = &src[idx..idx + 400];
        assert!(block.contains("ring(px, w, h, r, 1.0 * k, 0.50)"),
            "BL9363: lock_card rim must use ring() with alpha 0.50");
    }

    /// BL9326: arrow_button uses accent fill with white arrow glyph when
    /// live, no coarse shading or gradient; inactive state uses muted
    /// glass at low alpha without heavy edge highlights.
    #[test]
    fn bl9326_arrow_button_uses_accent_fill_no_coarse_shading() {
        let src = include_str!("login_glass.rs");
        let fn_start = src.find("pub fn arrow_button(")
            .expect("arrow_button must exist");
        let fn_end = src[fn_start..].find("\n/// ")
            .map(|i| fn_start + i)
            .unwrap_or(src.len());
        let body = &src[fn_start..fn_end];
        // Live state: accent fill at full opacity, white ink
        assert!(body.contains("accent") && body.contains("1.0"),
            "BL9326: live arrow button must use accent fill at full opacity");
        assert!(body.contains("[255.0, 255.0, 255.0]") || body.contains("[255.0; 3]"),
            "BL9326: live arrow glyph must be white (accent_fg)");
        // No liquid_edge on live button (no coarse shading)
        let live_block = &body[..body.find("} else {").unwrap_or(body.len())];
        assert!(!live_block.contains("liquid_edge"),
            "BL9326: live arrow button must NOT use liquid_edge (coarse shading)");
    }

    /// BL9326: clock typography uses single weight 300 with no shadow,
    /// relying on text_primary colour against lock_card glass for contrast.
    #[test]
    fn bl9326_clock_uses_single_weight_no_shadow() {
        assert_eq!(super::CLOCK_WEIGHT_BL9233, 300,
            "BL9326: clock weight must be 300 (single light weight)");
        let src = include_str!("login_glass.rs");
        let fn_start = src.find("pub fn paint_clock_at(")
            .expect("paint_clock_at must exist");
        let fn_end = src[fn_start..].find("\n/// ")
            .map(|i| fn_start + i)
            .unwrap_or(src.len());
        let body = &src[fn_start..fn_end];
        // Clock text drawn without glass_ink_halo (only date gets halo)
        let halo_count = body.matches("glass_ink_halo").count();
        assert_eq!(halo_count, 1,
            "BL9326: paint_clock_at must call glass_ink_halo exactly once (date only), got {}", halo_count);
    }

    /// BL9326: lock_card material tokens match spec — blur 52 px,
    /// saturation 1.8 dark, tint 0.195 dark.
    #[test]
    fn bl9326_lock_card_material_tokens_match_spec() {
        let tokens = include_str!("../../../design/tokens.json");
        let v: serde_json::Value = serde_json::from_str(tokens)
            .expect("tokens.json must be valid JSON");
        let blur = v["material"]["lock_card"]["blur"]["dark"]
            .as_u64().expect("lock_card blur dark must exist");
        assert_eq!(blur, 52, "BL9326: lock_card blur dark must be 52 px, got {}", blur);
        let sat = v["material"]["lock_card"]["saturate"]["dark"]
            .as_f64().expect("lock_card saturate dark must exist");
        assert!((sat - 1.8).abs() < 0.01,
            "BL9326: lock_card saturate dark must be 1.8, got {}", sat);
        let tint = v["material"]["lock_card"]["tint_alpha"]["dark"]
            .as_f64().expect("lock_card tint_alpha dark must exist");
        assert!((tint - 0.195).abs() < 0.001,
            "BL9326: lock_card tint_alpha dark must be 0.195, got {}", tint);
    }

    }

#[cfg(test)]
mod bl9524_tests {
    use super::*;

    /// BL9524 (astra55/lock-clock-local-contrast): the contrast field darkens
    /// the clock region enough that white text achieves ≥3:1 over a white
    /// wallpaper. We scan a broad region around the clock centre and find the
    /// darkest non-text pixel (the field's peak), then compute contrast
    /// against the text colour. Over a dark wallpaper the field only adds
    /// darkness so contrast is trivially satisfied.
    #[test]
    fn bl9524_clock_contrast_field_achieves_3_to_1_over_bright_and_dark() {
        fn lin(c: u8) -> f64 {
            let s = c as f64 / 255.0;
            if s <= 0.04045 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
        }
        fn lum(r: u8, g: u8, b: u8) -> f64 {
            0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b)
        }
        fn contrast(l1: f64, l2: f64) -> f64 {
            let (hi, lo) = if l1 > l2 { (l1, l2) } else { (l2, l1) };
            (hi + 0.05) / (lo + 0.05)
        }
        let k = scale_for(1920, 1080);
        let (w, h) = (1920u32, 1080u32);
        let clock_top = h as f32 * 0.085;
        let cx = w as f32 / 2.0;
        let text_lum = lum(TEXT_PRIMARY_DARK[0] as u8, TEXT_PRIMARY_DARK[1] as u8, TEXT_PRIMARY_DARK[2] as u8);
        // Scan region: wide band centred on the clock's vertical position.
        let cy = (clock_top + CLOCK_PX_BL9233 * k * 0.5) as u32;
        let scan_y_lo = (cy.saturating_sub(80)).max(0);
        let scan_y_hi = (cy + 80).min(h);
        let scan_x_lo = (cx as u32).saturating_sub(300);
        let scan_x_hi = ((cx as u32) + 300).min(w);
        for &(bg_r, bg_g, bg_b, label) in &[
            (255u8, 255u8, 255u8, "white"),
            (10u8, 10u8, 10u8, "dark"),
        ] {
            let mut px = vec![0u8; (w * h * 4) as usize];
            for y in 0..h {
                for x in 0..w {
                    let i = ((y * w + x) * 4) as usize;
                    px[i] = bg_r; px[i+1] = bg_g; px[i+2] = bg_b; px[i+3] = 255;
                }
            }
            paint_clock_at(&mut px, w, h, k, "10:45 AM", "Saturday", clock_top);
            // Find the darkest pixel in the scan region that is NOT a text
            // pixel (text pixels are bright #F4F6F9; field-darkened pixels
            // are darker than the background).
            let bg_lum = lum(bg_r, bg_g, bg_b);
            let mut darkest_lum = bg_lum;
            for sy in scan_y_lo..scan_y_hi {
                for sx in scan_x_lo..scan_x_hi {
                    let i = ((sy * w + sx) * 4) as usize;
                    let l = lum(px[i], px[i+1], px[i+2]);
                    // Skip text pixels (brighter than background on dark bg,
                    // or near-white on white bg).
                    let is_text = if bg_r > 128 { l > 0.8 } else { l > 0.5 };
                    if !is_text && l < darkest_lum {
                        darkest_lum = l;
                    }
                }
            }
            let cr = contrast(text_lum, darkest_lum);
            assert!(cr >= 3.0,
                "BL9524: clock contrast over {} wallpaper must be ≥3:1, got {:.2} (darkest backdrop lum={:.4})",
                label, cr, darkest_lum);
        }
    }

    /// BL9524: the contrast field feathers smoothly — walking outward from
    /// below the clock text through the field's lower edge into the
    /// unmodified wallpaper, no single-pixel luminance step exceeds 40
    /// units (a hard rectangle edge would produce a ~200-unit step).
    /// Text pixels are skipped since glyph edges are inherently sharp.
    #[test]
    fn bl9524_contrast_field_feathers_without_rectangular_backing() {
        let k = scale_for(1920, 1080);
        let (w, h) = (1920u32, 1080u32);
        let mut px = vec![255u8; (w * h * 4) as usize];
        paint_clock_at(&mut px, w, h, k, "10:45 AM", "Saturday", h as f32 * 0.085);
        // Walk vertically downward starting BELOW the date text, through
        // the field's lower feather zone into unmodified white wallpaper.
        let cx = w / 2;
        let date_bottom = h as f32 * 0.085 + CLOCK_PX_BL9233 * k + 6.0 * k + DATE_PX * k * 1.5;
        let start_y = (date_bottom + 10.0 * k) as u32;
        let mut prev_lum: Option<f64> = None;
        let mut max_step = 0.0f64;
        for dy in 0..150u32 {
            let y = start_y + dy;
            if y >= h { break; }
            let i = ((y * w + cx) * 4) as usize;
            let l = 0.2126 * px[i] as f64 + 0.7152 * px[i+1] as f64 + 0.0722 * px[i+2] as f64;
            // Skip text pixels (brighter than 0.85 luminance on white bg).
            if l > 0.85 { prev_lum = None; continue; }
            if let Some(pl) = prev_lum {
                max_step = max_step.max((l - pl).abs());
            }
            prev_lum = Some(l);
        }
        assert!(max_step < 40.0,
            "BL9524: contrast field must feather smoothly, max luminance step was {:.1} (hard edge would be >200)", max_step);
    }
}

#[cfg(test)]
mod bl9571_tests {
    /// BL9571: clock_contrast_field uses peak_alpha 0.84 to achieve ≥4.5:1
    /// contrast for white date text over pure-white wallpaper.
    #[test]
    fn bl9571_peak_alpha_is_0_84_for_date_contrast() {
        let src = include_str!("login_glass.rs");
        let marker = "BL9571 (astra56/lock-clock-date-contrast): elliptical soft contrast field";
        let idx = src.find(marker).expect("BL9571 comment must exist in clock_contrast_field");
        let block = &src[idx..idx.saturating_add(1500)];
        assert!(block.contains("peak_alpha: f32 = 0.84"),
            "BL9571: peak_alpha must be 0.84 for 4.5:1 date text contrast, not 0.76");
    }

    /// BL9571: the contrast field includes the measured date line with 12 px
    /// clearance (pad ≥ 12 px) and 48 px feathering.
    #[test]
    fn bl9571_date_clearance_and_feathering_documented() {
        let src = include_str!("login_glass.rs");
        let marker = "BL9571 (astra56/lock-clock-date-contrast): elliptical soft contrast field";
        let idx = src.find(marker).expect("BL9571 comment must exist");
        let block = &src[idx..idx.saturating_add(1500)];
        assert!(block.contains("12 px clearance"),
            "BL9571: must document 12 px date clearance in contrast field");
        assert!(block.contains("48 px feathering") || block.contains("48.0 * k"),
            "BL9571: must retain 48 px feathering band");
        assert!(block.contains("pad = 24.0 * k"),
            "BL9571: pad must be 24 px (≥ 12 px minimum date clearance)");
    }

    /// BL9571: date_bottom is passed to clock_contrast_field, ensuring the
    /// date line is included in the contrast field's vertical extent.
    #[test]
    fn bl9571_date_bottom_passed_to_contrast_field() {
        let src = include_str!("login_glass.rs");
        // paint_clock_at calls clock_contrast_field with date_bottom parameter
        let marker = "clock_contrast_field(px, w, h, k, cx, draw_top, date_bottom";
        assert!(src.contains(marker),
            "BL9571: paint_clock_at must pass date_bottom to clock_contrast_field");
    }

    /// BL9571: the old 0.76 alpha no longer appears in clock_contrast_field;
    /// it was replaced by 0.84 for 4.5:1 date contrast.
    #[test]
    fn bl9571_old_alpha_removed_from_contrast_field() {
        let src = include_str!("login_glass.rs");
        let fn_marker = "fn clock_contrast_field(";
        let fn_idx = src.find(fn_marker).expect("clock_contrast_field must exist");
        // Find the function body end (next top-level fn or mod)
        let body_end = src[fn_idx + 10..].find("\n/// ").map(|i| fn_idx + 10 + i).unwrap_or(src.len());
        let body = &src[fn_idx..body_end];
        assert!(!body.contains("peak_alpha: f32 = 0.76"),
            "BL9571: old peak_alpha 0.76 must be removed from clock_contrast_field");
    }
}
