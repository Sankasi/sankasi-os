//! Desktop sheaf, unfurled card (docs/design/desktop-sheaf.md section 4.1): 78 x 98 at scale 1.0 with its
//! thumbnail, its own filename, hairline border and shadow.
//!
//! This module draws one card; where the arc puts it and how it moves belong to the sheaf model in the
//! desktop-actions crate. What section 4.1 leaves visual stays "design spec (pending)" and takes existing theme
//! colours from the caller: the card fill, the filename ink, the thumbnail corner radius and the filename side
//! padding.

use super::sheaf_tablet::{squircle_pixel_coverage, Appearance, Canvas, PtRect, Thumb};
use sankasi_desktop_actions::sheaf::folder::Kind;
use sankasi_desktop_actions::sheaf::thumbs::CardFace;

/// Card size at scale 1.0, points.
pub const CARD_W: f32 = 78.0;
pub const CARD_H: f32 = 98.0;
/// Card corner radius, points.
pub const CARD_CORNER: f32 = 12.0;
/// Thumbnail side, points; centred horizontally.
pub const THUMB_SIDE: f32 = 64.0;
/// Distance from the card top to the thumbnail top, points.
pub const THUMB_TOP: f32 = 8.0;
/// Distance from the thumbnail bottom to the filename line top, points.
pub const NAME_GAP: f32 = 6.0;
/// Filename size, points.
pub const NAME_PT: f32 = 11.0;
/// Hairline border width, points.
pub const BORDER_PT: f32 = 1.0;
/// Border alpha: white in the dark appearance, black in the light one.
pub const BORDER_ALPHA_DARK: f32 = 0.08;
pub const BORDER_ALPHA_LIGHT: f32 = 0.06;
/// Shadow: blur radius, alpha and downward offset, points.
pub const SHADOW_BLUR: f32 = 18.0;
pub const SHADOW_ALPHA: f32 = 0.22;
pub const SHADOW_DY: f32 = 6.0;
/// Side padding of the filename line, points (design spec pending).
pub const NAME_PAD: f32 = 6.0;
/// Thumbnail corner radius, points (design spec pending).
pub const THUMB_CORNER: f32 = 8.0;

const ELLIPSIS: char = '\u{2026}';

/// Where the parts of a card at `origin` (points) sit, in points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CardLayout {
    pub card: PtRect,
    pub thumb: PtRect,
    /// The filename line box: thumbnail bottom + 6pt down, to the card bottom.
    pub name: PtRect,
}

impl CardLayout {
    pub fn at(x: f32, y: f32) -> CardLayout {
        let card = PtRect::new(x, y, CARD_W, CARD_H);
        let thumb = PtRect::new(x + (CARD_W - THUMB_SIDE) / 2.0, y + THUMB_TOP, THUMB_SIDE, THUMB_SIDE);
        let top = thumb.bottom() + NAME_GAP;
        let name = PtRect::new(x + NAME_PAD, top, CARD_W - 2.0 * NAME_PAD, y + CARD_H - top);
        CardLayout { card, thumb, name }
    }
}

/// What a card announces beyond its picture: the tooltip and the accessibility label both carry the full name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CardText {
    pub tooltip: String,
    pub accessibility_label: String,
}

pub fn card_text(filename: &str) -> CardText {
    CardText { tooltip: filename.to_string(), accessibility_label: filename.to_string() }
}

/// `text` cut in the middle with an ellipsis until `measure(result) <= max_w`: the head and the tail survive
/// (a filename ends in its extension). A text that already fits comes back unchanged.
pub fn middle_truncate(text: &str, max_w: f32, measure: impl Fn(&str) -> f32) -> String {
    if measure(text) <= max_w {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    // keep `k` characters in total, the tail one longer than the head when odd (the extension matters more)
    for k in (0..chars.len()).rev() {
        let head = k / 2;
        let tail = k - head;
        let mut s: String = chars[..head].iter().collect();
        s.push(ELLIPSIS);
        s.extend(chars[chars.len() - tail..].iter());
        if measure(&s) <= max_w {
            return s;
        }
    }
    ELLIPSIS.to_string()
}

fn blend(px: &mut [u8], o: usize, rgb: [u8; 3], a: f32) {
    if a <= 0.0 {
        return;
    }
    let da = px[o + 3] as f32 / 255.0;
    let out = a + da * (1.0 - a);
    for c in 0..3 {
        px[o + c] = ((rgb[c] as f32 * a + px[o + c] as f32 * da * (1.0 - a)) / out).round().clamp(0.0, 255.0) as u8;
    }
    px[o + 3] = (out * 255.0).round().clamp(0.0, 255.0) as u8;
}

/// What a card is drawn from.
pub struct CardPaint<'a> {
    pub appearance: Appearance,
    /// Card fill and filename ink: existing theme colours.
    pub fill: [u8; 3],
    pub ink: [u8; 3],
    pub thumb: &'a Thumb,
}

fn filename_width(font: &ab_glyph::FontRef<'_>, text: &str, size: f32) -> f32 {
    use ab_glyph::{Font, ScaleFont};
    let sc = font.as_scaled(size);
    text.chars().map(|c| sc.h_advance(sc.glyph_id(c))).sum()
}

/// Paint one card with its top-left corner at (`x`, `y`) points: shadow, fill, border, thumbnail, filename.
pub fn paint_card(canvas: &mut Canvas, x: f32, y: f32, filename: &str, p: &CardPaint) -> CardLayout {
    paint_card_shadowed(canvas, x, y, filename, p, (SHADOW_BLUR, SHADOW_ALPHA))
}

/// [`paint_card`] with the shadow as (blur pt, alpha): the hovered card lifts it to 26pt / 0.28 (section 7.3).
pub fn paint_card_shadowed(canvas: &mut Canvas, x: f32, y: f32, filename: &str, p: &CardPaint, shadow: (f32, f32)) -> CardLayout {
    let l = CardLayout::at(x, y);
    let k = canvas.scale as f32;
    let (w, h) = (canvas.w, canvas.h);
    let (cx0, cy0, cw, ch) = (l.card.x * k, l.card.y * k, l.card.w * k, l.card.h * k);
    let radius = CARD_CORNER * k;

    // Shadow: 0 -> 18pt blur at 0.22 alpha, 6pt down. Alpha falls off smoothly with the distance outside the
    // card (offset down), reaching 0 at the blur radius.
    let (blur_pt, shadow_alpha) = shadow;
    let blur = blur_pt * k;
    let (sy0, sy1) = ((cy0 - blur).floor() as i32, (cy0 + ch + blur + SHADOW_DY * k).ceil() as i32);
    for py in sy0.max(0)..sy1.min(h as i32) {
        for px in ((cx0 - blur).floor() as i32).max(0)..((cx0 + cw + blur).ceil() as i32).min(w as i32) {
            let (fx, fy) = (px as f32 + 0.5 - cx0, py as f32 + 0.5 - cy0 - SHADOW_DY * k);
            let d = rect_distance(fx, fy, cw, ch, radius);
            let t = (1.0 - d / blur).clamp(0.0, 1.0);
            let a = shadow_alpha * t * t * (3.0 - 2.0 * t);
            if a > 0.0 {
                let o = ((py as u32 * w + px as u32) * 4) as usize;
                blend(&mut canvas.px, o, [0, 0, 0], a);
            }
        }
    }

    // Fill and 1pt hairline border (border = the outer shape minus the shape inset by 1pt).
    let bw = BORDER_PT * k;
    let (border_rgb, border_a) = match p.appearance {
        Appearance::Dark => ([255u8; 3], BORDER_ALPHA_DARK),
        Appearance::Light | Appearance::Tinted => ([0u8; 3], BORDER_ALPHA_LIGHT),
    };
    for py in cy0.floor() as i32..(cy0 + ch).ceil() as i32 {
        for px in cx0.floor() as i32..(cx0 + cw).ceil() as i32 {
            if px < 0 || py < 0 || px as u32 >= w || py as u32 >= h {
                continue;
            }
            let (fx, fy) = (px as f32 - cx0, py as f32 - cy0);
            let outer = squircle_pixel_coverage(fx, fy, cw, ch, radius);
            if outer <= 0.0 {
                continue;
            }
            let inner = squircle_pixel_coverage(fx - bw, fy - bw, cw - 2.0 * bw, ch - 2.0 * bw, radius - bw);
            let o = ((py as u32 * w + px as u32) * 4) as usize;
            blend(&mut canvas.px, o, p.fill, outer);
            blend(&mut canvas.px, o, border_rgb, border_a * (outer - inner).max(0.0));
        }
    }

    // Thumbnail: 64 x 64, centred, 8pt from the top.
    let (tx0, ty0, ts) = (l.thumb.x * k, l.thumb.y * k, l.thumb.w * k);
    for py in 0..ts as u32 {
        for px in 0..ts as u32 {
            let cov = squircle_pixel_coverage(px as f32, py as f32, ts, ts, THUMB_CORNER * k);
            let rgb = {
                let sx = (px * p.thumb.w / ts as u32).min(p.thumb.w - 1);
                let sy = (py * p.thumb.h / ts as u32).min(p.thumb.h - 1);
                let o = ((sy * p.thumb.w + sx) * 3) as usize;
                [p.thumb.rgb[o], p.thumb.rgb[o + 1], p.thumb.rgb[o + 2]]
            };
            let (gx, gy) = (tx0 as u32 + px, ty0 as u32 + py);
            if gx < w && gy < h {
                blend(&mut canvas.px, ((gy * w + gx) * 4) as usize, rgb, cov);
            }
        }
    }

    // Filename: one line, 11pt, middle-truncated, its line box starting 6pt under the thumbnail.
    let font = super::inter_font_weight(500.0);
    let size = NAME_PT * k;
    let shown = middle_truncate(filename, l.name.w * k, |s| filename_width(&font, s, size));
    let tw = filename_width(&font, &shown, size);
    let nx = (l.name.x * k + (l.name.w * k - tw) / 2.0).max(0.0) as u32;
    super::draw_aa_text(&mut canvas.px, w, h, nx, (l.name.y * k) as u32, &shown, [p.ink[0], p.ink[1], p.ink[2], 255], &font, size);
    l
}

/// The picture of a kind glyph, `side` x `side` pixels: a flat plate with a centred mark. Deterministic and static, so a
/// card waiting for its thumbnail never changes from frame to frame (section 11.2). The plate colours and the mark
/// artwork are design spec (pending); these are placeholders from the kind alone.
pub fn kind_glyph(kind: Kind, side: u32) -> Thumb {
    let plate: [u8; 3] = match kind {
        Kind::Folder => [120, 160, 220],
        Kind::Image => [150, 200, 150],
        Kind::Document => [220, 220, 225],
        Kind::Audio => [200, 150, 210],
        Kind::Video => [220, 160, 120],
        Kind::Archive => [200, 190, 130],
        Kind::Other => [190, 190, 190],
    };
    let mut rgb = Vec::with_capacity((side * side * 3) as usize);
    for y in 0..side {
        for x in 0..side {
            let (dx, dy) = (x as i32 - side as i32 / 2, y as i32 - side as i32 / 2);
            let mark = dx.abs() < side as i32 / 6 && dy.abs() < side as i32 / 6;
            let c = if mark { plate.map(|v| v / 2) } else { plate };
            rgb.extend(c);
        }
    }
    Thumb { w: side, h: side, rgb }
}

/// What a card draws for `face`: its thumbnail once it has arrived, its kind glyph until then.
pub fn face_thumb(face: &CardFace, side: u32) -> Thumb {
    match face {
        CardFace::KindGlyph(k) => kind_glyph(*k, side),
        CardFace::Thumbnail(p) => Thumb { w: p.w, h: p.h, rgb: p.rgb.clone() },
    }
}

/// Distance from the point (`x`, `y`) to the rounded rectangle `w` x `h` with corner radius `r`: 0 inside.
fn rect_distance(x: f32, y: f32, w: f32, h: f32, r: f32) -> f32 {
    let (hx, hy) = (w / 2.0 - r, h / 2.0 - r);
    let (dx, dy) = ((x - w / 2.0).abs() - hx, (y - h / 2.0).abs() - hy);
    ((dx.max(0.0).powi(2) + dy.max(0.0).powi(2)).sqrt() + dx.max(dy).min(0.0) - r).max(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const BG: [u8; 3] = [120, 130, 140];
    const FILL: [u8; 3] = [240, 240, 240];
    const INK: [u8; 3] = [10, 10, 10];
    const THUMB: [u8; 3] = [200, 30, 30];

    fn opaque(scale: u32) -> Canvas {
        let mut c = Canvas::transparent(140 * scale, 170 * scale, scale);
        for p in c.px.chunks_exact_mut(4) {
            p.copy_from_slice(&[BG[0], BG[1], BG[2], 255]);
        }
        c
    }

    fn render(scale: u32, name: &str, appearance: Appearance) -> (Canvas, CardLayout) {
        let mut c = opaque(scale);
        let thumb = Thumb { w: 8, h: 8, rgb: THUMB.repeat(64) };
        let l = paint_card(&mut c, 30.0, 20.0, name, &CardPaint { appearance, fill: FILL, ink: INK, thumb: &thumb });
        (c, l)
    }

    fn at(c: &Canvas, x: u32, y: u32) -> [u8; 3] {
        let o = ((y * c.w + x) * 4) as usize;
        [c.px[o], c.px[o + 1], c.px[o + 2]]
    }

    fn near(a: [u8; 3], b: [u8; 3], tol: i32) -> bool {
        (0..3).all(|i| (a[i] as i32 - b[i] as i32).abs() <= tol)
    }

    /// Bounding box (device px, exclusive max) of the pixels satisfying `f` within the given device rectangle.
    fn bbox(c: &Canvas, r: (u32, u32, u32, u32), f: impl Fn([u8; 3]) -> bool) -> Option<(u32, u32, u32, u32)> {
        let (mut x0, mut y0, mut x1, mut y1) = (u32::MAX, u32::MAX, 0, 0);
        for y in r.1..r.3.min(c.h) {
            for x in r.0..r.2.min(c.w) {
                if f(at(c, x, y)) {
                    x0 = x0.min(x);
                    y0 = y0.min(y);
                    x1 = x1.max(x + 1);
                    y1 = y1.max(y + 1);
                }
            }
        }
        (x1 > x0).then_some((x0, y0, x1, y1))
    }

    #[test]
    fn bl1558_card_is_78_by_98_with_a_64_square_thumbnail_8pt_from_the_top_centred() {
        for scale in [1u32, 2] {
            let k = scale as f32;
            let (c, l) = render(scale, "report.pdf", Appearance::Light);
            assert_eq!((l.card.w, l.card.h), (78.0, 98.0));
            assert_eq!((l.thumb.w, l.thumb.h), (64.0, 64.0));
            assert_eq!(l.thumb.y - l.card.y, 8.0, "8pt from the top");
            assert_eq!(l.thumb.x - l.card.x, (78.0 - 64.0) / 2.0, "centred horizontally");
            // measured: the thumbnail-coloured pixels
            let tb = bbox(&c, (0, 0, c.w, c.h), |p| near(p, THUMB, 2)).expect("thumbnail drawn");
            assert_eq!(((tb.2 - tb.0) as f32 / k, (tb.3 - tb.1) as f32 / k), (64.0, 64.0), "{scale}x thumbnail size");
            assert_eq!((tb.1 as f32 / k) - 20.0, 8.0, "{scale}x thumbnail top");
            assert_eq!((tb.0 as f32 / k) - 30.0, 7.0, "{scale}x thumbnail left (centred in 78)");
            // measured: the card itself (fill colour) spans 78 x 98
            let cb = bbox(&c, (0, 0, c.w, c.h), |p| near(p, FILL, 2)).expect("card drawn");
            assert!(((cb.2 - cb.0) as f32 / k - 78.0).abs() <= 2.5, "{scale}x card width {}", (cb.2 - cb.0) as f32 / k);
            assert!(((cb.3 - cb.1) as f32 / k - 98.0).abs() <= 2.5, "{scale}x card height {}", (cb.3 - cb.1) as f32 / k);
        }
    }

    #[test]
    fn bl1558_filename_line_starts_6pt_under_the_thumbnail() {
        for scale in [1u32, 2] {
            let k = scale as f32;
            let (c, l) = render(scale, "report.pdf", Appearance::Light);
            assert_eq!(l.name.y - l.thumb.bottom(), 6.0);
            let (x0, x1) = ((l.card.x * k) as u32 + 4 * scale, ((l.card.right()) * k) as u32 - 4 * scale);
            let ink = |p: [u8; 3]| p[0] < 120 && p[1] < 120 && p[2] < 120 && p[0] < 100;
            // nothing between the thumbnail bottom and the line top
            let gap = bbox(&c, (x0, (l.thumb.bottom() * k) as u32, x1, (l.name.y * k) as u32), ink);
            assert!(gap.is_none(), "{scale}x the 6pt gap is empty");
            let line = bbox(&c, (x0, (l.name.y * k) as u32, x1, (l.card.bottom() * k) as u32), ink).expect("filename ink");
            assert!(line.1 as f32 / k - l.name.y <= 4.0, "{scale}x the line starts at its box top ({})", line.1 as f32 / k - l.name.y);
            assert!(line.3 as f32 / k <= l.card.bottom(), "{scale}x the line stays inside the card");
        }
    }

    #[test]
    fn bl1558_a_40_character_filename_is_middle_truncated_to_one_line() {
        let long = "quarterly-financial-report-final-v12.pdf";
        assert_eq!(long.chars().count(), 40);
        for scale in [1u32, 2] {
            let k = scale as f32;
            let (c, l) = render(scale, long, Appearance::Light);
            let font = crate::shell::inter_font_weight(500.0);
            let shown = middle_truncate(long, l.name.w * k, |s| filename_width(&font, s, NAME_PT * k));
            assert!(shown.contains(ELLIPSIS) && shown.starts_with("quar") && shown.ends_with(".pdf"), "{shown}");
            assert!(shown.chars().count() < 40);
            // one line: all the ink sits within one text-height band, and inside the card width
            let (x0, x1) = ((l.card.x * k) as u32 + 1, (l.card.right() * k) as u32 - 1);
            let ink = |p: [u8; 3]| p[0] < 100 && p[1] < 100 && p[2] < 100;
            let line = bbox(&c, (x0, (l.name.y * k) as u32, x1, (l.card.bottom() * k) as u32 + 10 * scale), ink).expect("ink");
            assert!((line.3 - line.1) as f32 <= 13.0 * k, "{scale}x one line, height {}", line.3 - line.1);
            assert!(line.0 as f32 >= (l.card.x + NAME_PAD - 1.0) * k && line.2 as f32 <= (l.card.right() - NAME_PAD + 1.0) * k, "{scale}x within the padded card");
        }
        assert_eq!(middle_truncate("a.txt", 1000.0, |s| s.len() as f32), "a.txt");
    }

    #[test]
    fn bl1558_hairline_border_is_008_white_in_dark_and_006_black_in_light() {
        for scale in [1u32, 2] {
            let k = scale as f32;
            for (appearance, rgb, a) in [(Appearance::Dark, 255.0, 0.08), (Appearance::Light, 0.0, 0.06)] {
                let (c, l) = render(scale, "x", appearance);
                // the first row of the card on a straight stretch of the top edge
                let (x, y) = (((l.card.x + 39.0) * k) as u32, (l.card.y * k) as u32);
                let want = FILL.map(|f| (f as f32 * (1.0 - a) + rgb * a).round() as u8);
                assert!(near(at(&c, x, y), want, 2), "{scale}x {appearance:?} border pixel {:?} want {:?}", at(&c, x, y), want);
                // and one point in, it is plain card fill
                assert!(near(at(&c, x, y + 2 * scale), FILL, 1), "{scale}x inside the border");
            }
        }
    }

    #[test]
    fn bl1558_shadow_falls_6pt_down_and_fades_over_18pt() {
        for scale in [1u32, 2] {
            let k = scale as f32;
            let (c, l) = render(scale, "x", Appearance::Light);
            let x = ((l.card.x + 39.0) * k) as u32;
            let below = |dy: f32| at(&c, x, ((l.card.bottom() + dy) * k) as u32)[0] as i32;
            let above = |dy: f32| at(&c, x, ((l.card.y - dy) * k) as u32)[0] as i32;
            let bg = BG[0] as i32;
            assert!(below(1.0) < bg - 8, "{scale}x shadow darkens just under the card");
            assert!(below(1.0) < below(10.0) && below(10.0) < below(16.0), "{scale}x it fades going down");
            assert_eq!(below(24.0), bg, "{scale}x gone past the blur");
            assert!(above(1.0) > below(1.0), "{scale}x offset downward: lighter above than below");
            assert!(bg - below(1.0) <= (0.22 * bg as f32).ceil() as i32 + 1, "{scale}x never darker than 0.22 alpha");
        }
    }

    #[test]
    fn bl1558_tooltip_and_accessibility_label_carry_the_full_name() {
        let long = "quarterly-financial-report-final-v12.pdf";
        let t = card_text(long);
        assert_eq!(t.tooltip, long);
        assert_eq!(t.accessibility_label, long);
    }

    #[test]
    fn bl1653_hovered_shadow_is_wider_and_darker_than_the_resting_one() {
        let thumb = Thumb { w: 8, h: 8, rgb: THUMB.repeat(64) };
        let paint = |shadow: (f32, f32)| {
            let mut c = opaque(1);
            paint_card_shadowed(&mut c, 30.0, 20.0, "x", &CardPaint { appearance: Appearance::Light, fill: FILL, ink: INK, thumb: &thumb }, shadow);
            c
        };
        let (rest, hover) = (paint((18.0, 0.22)), paint((26.0, 0.28)));
        let x = 69;
        let below = |c: &Canvas, dy: u32| at(c, x, 118 + dy)[0] as i32;
        assert!(below(&hover, 2) < below(&rest, 2), "darker just under the card");
        assert!(below(&hover, 20) < below(&rest, 20), "and it reaches further");
        assert_eq!(below(&rest, 30), BG[0] as i32);
    }

    #[test]
    fn bl1655_card_pixels_equal_the_kind_glyph_until_the_thumbnail_arrives() {
        use sankasi_desktop_actions::sheaf::thumbs::ThumbPixels;
        let paint = |face: &CardFace| {
            let mut c = opaque(1);
            let t = face_thumb(face, 64);
            paint_card(&mut c, 30.0, 20.0, "photo.png", &CardPaint { appearance: Appearance::Light, fill: FILL, ink: INK, thumb: &t });
            c.px
        };
        let glyph = CardFace::KindGlyph(Kind::Image);
        let frames: Vec<_> = (0..5).map(|_| paint(&glyph)).collect();
        assert!(frames.windows(2).all(|w| w[0] == w[1]), "no frame-to-frame change while the thumbnail is pending");
        let mut direct = opaque(1);
        let g = kind_glyph(Kind::Image, 64);
        paint_card(&mut direct, 30.0, 20.0, "photo.png", &CardPaint { appearance: Appearance::Light, fill: FILL, ink: INK, thumb: &g });
        assert_eq!(frames[0], direct.px, "the card buffer is the kind glyph card");
        // the thumbnail arrives: the card changes, once
        let arrived = CardFace::Thumbnail(ThumbPixels { w: 2, h: 2, rgb: [10u8, 90, 200].repeat(4) });
        assert_ne!(paint(&arrived), frames[0]);
        assert_eq!(paint(&arrived), paint(&arrived));
        // different kinds draw different glyphs, and none is blank
        assert_ne!(kind_glyph(Kind::Image, 64), kind_glyph(Kind::Audio, 64));
        assert!(kind_glyph(Kind::Other, 64).rgb.iter().any(|&b| b > 0));
    }
}
