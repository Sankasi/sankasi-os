//! BL9950 (owner: "the Slack icon is blurry"): an app's tray picture made into a template like the system's glyphs when its alpha alone does
//! not say what it shows. Slack sends one picture, 22 x 22: a white mark with a black outline and a red badge. Painted in the bar's ink by its
//! alpha, outline, mark and badge became one blob, and the bar drew it half again as large.

use tiny_skia::{Pixmap, PremultipliedColorU8};

type Rgb = [u8; 3];

/// What the picture is made of, by coverage.
#[derive(Default)]
struct Parts {
    light: f32,
    dark: f32,
    vivid: f32,
}

/// Straight colour of a premultiplied pixel.
fn straight(p: &[u8]) -> [f32; 3] {
    let a = p[3].max(1) as f32;
    [p[0], p[1], p[2]].map(|c| (c as f32 * 255.0 / a).min(255.0))
}

fn vivid(c: [f32; 3]) -> bool {
    let (hi, lo) = (c[0].max(c[1]).max(c[2]), c[0].min(c[1]).min(c[2]));
    hi - lo > 70.0 && hi > 0.0 && (hi - lo) / hi > 0.45
}

fn luma(c: [f32; 3]) -> f32 {
    0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2]
}

/// The template of the premultiplied RGBA picture, at least `px` tall: a light mark's dark outline is empty space, a badge keeps its colour,
/// and the edges of one that had to grow are as sharp as a glyph's. None when the alpha says it all and there are pixels enough: such
/// a picture takes the usual way.
pub fn template(w: u32, h: u32, rgba: &[u8], ink: Rgb, px: f32) -> Option<Pixmap> {
    if w == 0 || h == 0 || rgba.len() < (w * h * 4) as usize {
        return None;
    }
    let mut parts = Parts::default();
    for p in rgba[..(w * h * 4) as usize].chunks_exact(4).filter(|p| p[3] >= 32) {
        let (c, a) = (straight(p), p[3] as f32 / 255.0);
        match () {
            _ if vivid(c) => parts.vivid += a,
            _ if luma(c) > 170.0 => parts.light += a,
            _ if luma(c) < 85.0 => parts.dark += a,
            _ => {}
        }
    }
    let all = (parts.light + parts.dark + parts.vivid).max(1.0);
    let outlined = parts.light > 0.12 * all && parts.dark > 0.12 * all;
    // a badge on a neutral mark; a picture that is mostly colour (Claude's mark) is the mark itself
    let badged = parts.vivid > 0.04 * all && parts.vivid < 0.6 * all && parts.light + parts.dark > 0.3 * all;
    let small = (h as f32) < px;
    if !(outlined || badged || small) {
        return None;
    }
    let mut mark = Pixmap::new(w, h)?;
    for (q, p) in mark.pixels_mut().iter_mut().zip(rgba.chunks_exact(4)) {
        if p[3] == 0 {
            continue;
        }
        let (c, a) = (straight(p), p[3] as f32 / 255.0);
        let hi = c[0].max(c[1]).max(c[2]);
        let (colour, a) = if badged && vivid(c) {
            // its edge runs into the outline: darker there is less of it, not a darker red
            (c.map(|v| v * 255.0 / hi), a * (hi / 255.0).min(1.0))
        } else {
            (ink.map(|v| v as f32), if outlined { a * luma(c) / 255.0 } else { a })
        };
        *q = premul(colour, a);
    }
    if !small {
        return Some(mark);
    }
    // grown to twice the place's size (the fit takes it down), then the soft edge made as steep as it was
    let k = (2.0 * px / h as f32).ceil();
    let mut big = Pixmap::new(w * k as u32, h * k as u32)?;
    let paint = tiny_skia::PixmapPaint { quality: tiny_skia::FilterQuality::Bicubic, ..Default::default() };
    big.draw_pixmap(0, 0, mark.as_ref(), &paint, tiny_skia::Transform::from_scale(k, k), None);
    for q in big.pixels_mut() {
        if q.alpha() == 0 {
            continue;
        }
        let c = straight(&[q.red(), q.green(), q.blue(), q.alpha()]);
        *q = premul(c, ((q.alpha() as f32 / 255.0 - 0.5) * k + 0.5).clamp(0.0, 1.0));
    }
    Some(big)
}

fn premul(c: [f32; 3], a: f32) -> PremultipliedColorU8 {
    let a8 = (a * 255.0).round() as u8;
    let m = c.map(|v| ((v * a).round() as u8).min(a8));
    PremultipliedColorU8::from_rgba(m[0], m[1], m[2], a8).unwrap_or(PremultipliedColorU8::TRANSPARENT)
}
