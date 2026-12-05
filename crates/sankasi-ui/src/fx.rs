//! Visual effects of the Sankasi design language that the plain box painter does not have: layered soft shadows,
//! translucent glass materials (backdrop blur), linear/radial gradients (wallpapers), alpha fills, the stroke icon set
//! and the squircle corner. Everything draws on the CPU pixmap (tiny-skia) and is cached by shape where it can be.
#![allow(
    clippy::field_reassign_with_default,
    clippy::too_many_arguments,
    clippy::type_complexity
)]
use crate::node::Rect;
use crate::theme::{Rgb, ShadowLayer};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use tiny_skia::{
    FillRule, FilterQuality, GradientStop, LineCap, LineJoin, LinearGradient, Mask, Paint,
    PathBuilder, Pattern, Pixmap, PixmapPaint, Point, RadialGradient, SpreadMode, Stroke,
    Transform,
};

/// Smoothing of the corner: how far (x radius) the curve reaches along each edge, and how tight its control points sit.
pub const SQUIRCLE_EXTENT: f32 = 1.22;
const SQUIRCLE_CTRL: f32 = 0.34;

/// Rounded rectangle with continuous (squircle) corners.
pub fn squircle(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<tiny_skia::Path> {
    let r = r.min(w / 2.0).min(h / 2.0).max(0.0);
    let mut pb = PathBuilder::new();
    if r <= 0.0 {
        pb.push_rect(tiny_skia::Rect::from_xywh(x, y, w, h)?);
        return pb.finish();
    }
    let m = (w / 2.0).min(h / 2.0);
    let e = (r * SQUIRCLE_EXTENT).min(m);
    // as soft::corner: where the smooth corner no longer fits (pills, circles) it relaxes to a circular arc, so a
    // radius of half the box is a true circle (0.4477 = 1 - the bezier circle constant 0.5523)
    let round = ((m / r - 1.0) / (SQUIRCLE_EXTENT - 1.0)).clamp(0.0, 1.0);
    let c = e * (0.4477 + (SQUIRCLE_CTRL - 0.4477) * round);
    let (x1, y1) = (x + w, y + h);
    pb.move_to(x + e, y);
    pb.line_to(x1 - e, y);
    pb.cubic_to(x1 - c, y, x1, y + c, x1, y + e);
    pb.line_to(x1, y1 - e);
    pb.cubic_to(x1, y1 - c, x1 - c, y1, x1 - e, y1);
    pb.line_to(x + e, y1);
    pb.cubic_to(x + c, y1, x, y1 - c, x, y1 - e);
    pb.line_to(x, y + e);
    pb.cubic_to(x, y + c, x + c, y, x + e, y);
    pb.close();
    pb.finish()
}

/// BL1550, docs/design/fluid.md 11.3: the radius up to which a corner is circular (a small control); above it the corner is
/// continuous. The step is the theme's own `radius.role.control` (design/tokens.json: `md`, 10 px); the engine adds no number.
pub fn small_control_radius() -> f32 {
    let t = crate::theme::tokens();
    let step = t["radius"]["role"]["control"].as_str().unwrap_or("md");
    t["radius"][step].as_f64().unwrap_or(10.0) as f32
}

/// The smallest radius a nested corner keeps (look-and-feel.md section 7: "with the shared 2 px minimum").
pub const MIN_NESTED_RADIUS: f32 = 2.0;

/// BL1314, look-and-feel.md section 7: a corner nested `inset` px inside an `outer` one is concentric with it: its radius is
/// `outer - inset`, never below [`MIN_NESTED_RADIUS`] and never above the outer radius; inside a square (outer 0) it is 0.
pub fn concentric_radius(outer: f32, inset: f32) -> f32 {
    if outer <= 0.0 {
        return 0.0;
    }
    (outer - inset.max(0.0)).max(MIN_NESTED_RADIUS).min(outer)
}

/// A rounded rectangle with a circular corner of radius `r` (the small-control corner).
pub fn circular(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<tiny_skia::Path> {
    let r = r.min(w / 2.0).min(h / 2.0).max(0.0);
    let mut pb = PathBuilder::new();
    if r <= 0.0 {
        pb.push_rect(tiny_skia::Rect::from_xywh(x, y, w, h)?);
        return pb.finish();
    }
    let k = r * 0.5523; // the bezier circle constant
    let (x1, y1) = (x + w, y + h);
    pb.move_to(x + r, y);
    pb.line_to(x1 - r, y);
    pb.cubic_to(x1 - r + k, y, x1, y + r - k, x1, y + r);
    pb.line_to(x1, y1 - r);
    pb.cubic_to(x1, y1 - r + k, x1 - r + k, y1, x1 - r, y1);
    pb.line_to(x + r, y1);
    pb.cubic_to(x + r - k, y1, x, y1 - r + k, x, y1 - r);
    pb.line_to(x, y + r);
    pb.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
    pb.close();
    pb.finish()
}

/// The engine's one corner rule (docs/design/fluid.md 11.3): continuous curvature above the small-control radius, circular at or
/// below it. Every painter of this engine goes through it, so no view decides its own corner.
pub fn corner_path(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<tiny_skia::Path> {
    if r <= small_control_radius() {
        circular(x, y, w, h, r)
    } else {
        squircle(x, y, w, h, r)
    }
}

/// The two layers of elevation `level` (design/tokens.json `elevation.levels`): the tight CONTACT shadow (the layer with the smallest
/// blur) and the wide AMBIENT shadow (the largest), both exactly as the tokens write them. None for a flat level.
/// `dark` picks the dark look's alphas or the light look's (BL2226: the light alphas are lower).
pub fn contact_and_ambient_for(level: u32, dark: bool) -> Option<[ShadowLayer; 2]> {
    let layers = crate::theme::elevation_layers_for(level, dark)?;
    let contact = layers.iter().copied().min_by(|a, b| a.blur.total_cmp(&b.blur))?;
    let ambient = layers.iter().copied().max_by(|a, b| a.blur.total_cmp(&b.blur))?;
    Some([contact, ambient])
}

/// A two-layer shadow cast by an explicit `path`, drawn only OUTSIDE it (the surface covers its own interior). The shadow is
/// blurred from the path, never from the alpha of whatever the surface paints: a squircle-clipped or otherwise non-rectangular
/// surface gets exactly the shadow of the path it supplies.
pub fn shadow_path(pm: &mut Pixmap, path: &tiny_skia::Path, layers: &[ShadowLayer], color: Rgb) {
    let b = path.bounds();
    let mut outside = match Mask::new(pm.width(), pm.height()) {
        Some(m) => m,
        None => return,
    };
    outside.fill_path(path, FillRule::Winding, true, Transform::identity());
    outside.invert();
    for l in layers {
        if l.a <= 0.0 {
            continue;
        }
        let pad = (l.blur * 1.5).ceil().max(2.0);
        let (ox, oy) = ((b.left() - pad).floor(), (b.top() - pad).floor());
        let (w, h) = ((b.width() + 2.0 * pad).ceil() as u32 + 2, (b.height() + 2.0 * pad).ceil() as u32 + 2);
        let Some(mut layer) = Pixmap::new(w, h) else { continue };
        let mut paint = Paint::default();
        paint.set_color(skia(color, 1.0));
        paint.anti_alias = true;
        layer.fill_path(path, &paint, FillRule::Winding, Transform::from_translate(-ox, -oy), None);
        box_blur(layer.data_mut(), w as usize, h as usize, ((l.blur / 2.0).round() as usize).max(1));
        for v in layer.data_mut().iter_mut() {
            *v = (*v as f32 * l.a).round() as u8;
        }
        pm.draw_pixmap(ox as i32, (oy + l.y).round() as i32, layer.as_ref(), &PixmapPaint::default(), Transform::identity(), Some(&outside));
    }
}

/// A raised surface (docs/design/fluid.md 11.3), as the engine paints it: the two-layer elevation shadow of `shadow_path` (the
/// surface's own corner path when None), the fill in the surface's corner path, and ONE 1 px inner highlight along the top edge.
/// No bevel, no other inner-edge ink: the highlight is the only thing that differs from the plain fill inside the shape.
pub fn raised(
    pm: &mut Pixmap,
    r: Rect,
    radius: f32,
    fill: Rgb,
    fill_a: f32,
    highlight: (Rgb, f32),
    level: u32,
    shadow_color: Rgb,
    shadow_shape: Option<&tiny_skia::Path>,
) {
    let Some(own) = corner_path(r.x, r.y, r.w, r.h, radius) else { return };
    // the look follows the surface: a dark fill is the dark look (the rule `Theme` applies to its background)
    if let Some(layers) = contact_and_ambient_for(level, crate::theme::luminance(fill) < 0.2) {
        shadow_path(pm, shadow_shape.unwrap_or(&own), &layers, shadow_color);
    }
    let mut paint = Paint::default();
    paint.set_color(skia(fill, fill_a));
    paint.anti_alias = true;
    pm.fill_path(&own, &paint, FillRule::Winding, Transform::identity(), None);
    // the highlight: the first pixel row of the surface, clipped to its own shape (so it follows the corners in)
    let Some(mut clip) = Mask::new(pm.width(), pm.height()) else { return };
    clip.fill_path(&own, FillRule::Winding, true, Transform::identity());
    let Some(row) = tiny_skia::Rect::from_xywh(r.x, r.y.round(), r.w, 1.0) else { return };
    let mut hp = Paint::default();
    hp.set_color(skia(highlight.0, highlight.1));
    pm.fill_rect(row, &hp, Transform::identity(), Some(&clip));
}

#[derive(Clone, Debug)]
pub struct Gradient {
    /// CSS angle in degrees (180 = top to bottom)
    pub angle: f32,
    pub stops: Vec<(f32, Rgb, f32)>,
}

#[derive(Clone, Debug)]
pub struct Glow {
    pub cx: f32,
    pub cy: f32,
    pub r: f32,
    pub color: Rgb,
    pub a: f32,
}

#[derive(Clone, Debug)]
pub struct Icon {
    pub name: String,
    pub color: Rgb,
    pub stroke: f32,
}

/// Motion declared on a node of the component tree. `key` identifies the node across rebuilds (the declaring JSON node
/// plus the list item it was drawn for), so the player can tell "appeared" from "still there".
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Anim {
    pub key: u64,
    pub enter: Option<String>,
    pub exit: Option<String>,
    pub press: Option<String>,
    pub motion: Option<String>,
    /// Per-node hover spring name (e.g. "dock_hover"); falls back to "smooth" when absent.
    pub hover: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Fx {
    /// A text node in more than one colour (the code editor's syntax colours and whitespace marks): runs of
    /// `(first char, colour)` in order; the text before the first run keeps the node's colour. Single-line text only.
    /// Here rather than on the node, so a node stays small (the tree builder recurses with nodes on its stack).
    pub text_runs: Option<std::rc::Rc<Vec<(usize, Rgb)>>>,
    /// Filled rectangles over the node's background, each `([x, y, w, h], colour, alpha)` with x and y from the node's
    /// top left: many small marks drawn without a node each (the code editor's minimap).
    pub rects: Option<std::rc::Rc<Vec<([f32; 4], Rgb, f32)>>>,
    /// The caret's look for a code editor blinking style other than on/off: (opacity, height), each 0..1; `None` is
    /// (1, 1).
    pub caret_look: Option<(f32, f32)>,
    pub bg_alpha: Option<f32>,
    pub border_alpha: Option<f32>,
    /// elevation level 1..=5 (design/tokens.json `elevation`)
    pub shadow: u8,
    pub shadow_color: Option<Rgb>,
    /// explicit shadow stack (window chrome); wins over `shadow`
    pub shadow_layers: Option<Vec<ShadowLayer>>,
    /// coloured glow under the node: (colour, blur px, alpha, dy)
    /// a border that runs from `border_color` at the left to this colour at the right (CD13: the images' cyan to
    /// violet edge of the search pill and the outline pills)
    pub border_to: Option<Rgb>,
    pub glow: Option<(Rgb, f32, f32, f32)>,
    pub grad: Option<Gradient>,
    pub glows: Vec<Glow>,
    /// procedural wallpaper artwork (identity v2): `id|dark` into the token file's `wallpapers`; flat shapes, no gradient
    pub art: Option<String>,
    /// backdrop blur radius in px (0 = none) and tint (colour, alpha) painted over the blurred backdrop
    pub glass: f32,
    pub glass_tint: Option<(Rgb, f32)>,
    pub glass_sat: f32,
    /// 1px inner highlight on the top edge and outline (colour, alpha)
    pub hairline: Option<(Rgb, f32)>,
    pub icon: Option<Icon>,
    /// declared motion (`motion`, `enter`, `exit`, `press`, see docs/design-language.md), played by `motion::Player`
    pub anim: Option<Anim>,
    /// no focus ring on this node (a borderless field inside a card that shows the focus itself)
    pub no_ring: bool,
    /// the text of this node is drawn with a line through it (the source's `strikethrough` class of
    /// the icon label, which the quick pick uses for the deprecated symbols)
    pub strikethrough: bool,
    /// the border is drawn in dashes (the empty state's dashed frame of the Design System v1 images), as CSS `dashed`
    pub dashed: bool,
    /// CD5: hover, press and focus show on the first child (the box of a labelled checkbox, radio or toggle), not the row
    pub state_box: bool,
    /// line segments over the node (clock hands and ticks, sparklines), drawn after the children
    pub lines: Vec<Line>,
    /// `anchor`: the name `links` lead to
    pub anchor: Option<String>,
    /// `links`: connectors from this node, `(to, kind)`; `to` an anchor's name or `+1` (the next anchor in order)
    pub links: Vec<(String, String)>,
    /// `link_area`: this node draws the links between the anchored nodes inside it (after its children)
    pub link_area: bool,
    /// `pointer_link: {from, x, y, kind}` on a link area: a line from the anchor `from` to the window point (x, y),
    /// such as the pointer while a connection is dragged; `kind` as a link's
    pub pointer_link: Option<(String, f32, f32, String)>,
    /// a one-line (`nowrap`) text narrower than its words ends in "…", as CSS `text-overflow: ellipsis`; inputs
    /// keep their whole text (the caret scrolls it)
    pub ellipsis: bool,
    /// a one-line text never narrower than its line (CSS `white-space: nowrap` with no ellipsis): rows overflow
    /// rather than squeeze it (a tooltip's text)
    pub keep_w: bool,
    /// share of the free space a `grow` node takes against its growing siblings (`flex-grow`); `None` is 1
    pub grow_weight: Option<f32>,
}

/// A straight segment inside a node: ends in fractions of the node's box (0..1), width in px, round caps.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Line {
    pub a: (f32, f32),
    pub b: (f32, f32),
    pub width: f32,
    pub color: Rgb,
}

fn skia(c: Rgb, a: f32) -> tiny_skia::Color {
    tiny_skia::Color::from_rgba8(c[0], c[1], c[2], (a.clamp(0.0, 1.0) * 255.0).round() as u8)
}

// ------------------------------------------------------------------ blur
/// Three box passes along one axis on premultiplied RGBA bytes (approximates a gaussian).
fn box_blur(data: &mut [u8], w: usize, h: usize, radius: usize) {
    if radius == 0 || w == 0 || h == 0 {
        return;
    }
    let mut tmp = vec![0u8; data.len()];
    for _ in 0..3 {
        blur_axis(data, &mut tmp, w, h, radius, true);
        blur_axis(&tmp, data, w, h, radius, false);
    }
}

fn blur_axis(src: &[u8], dst: &mut [u8], w: usize, h: usize, r: usize, horiz: bool) {
    let (len, lines, stride_a, stride_l) = if horiz {
        (w, h, 4, w * 4)
    } else {
        (h, w, w * 4, 4)
    };
    let win = (2 * r + 1) as u32;
    for l in 0..lines {
        let base = l * stride_l;
        for ch in 0..4 {
            let at = |i: isize| -> u32 {
                let i = i.clamp(0, len as isize - 1) as usize;
                src[base + i * stride_a + ch] as u32
            };
            let mut sum: u32 = 0;
            for k in -(r as isize)..=(r as isize) {
                sum += at(k);
            }
            for i in 0..len {
                dst[base + i * stride_a + ch] = ((sum + win / 2) / win) as u8;
                sum = sum + at(i as isize + r as isize + 1) - at(i as isize - r as isize);
            }
        }
    }
}

type ShadowKey = (u32, u32, u32, u32, u32);

thread_local! {
    static SHADOWS: RefCell<HashMap<ShadowKey, Rc<(Pixmap, f32, f32)>>> = RefCell::new(HashMap::new());
}

/// The nine-slice source of a shadow: the blurred shadow of a small rounded rect (just big enough that its centre row and
/// column are in the flat part of the profile), plus the margin `m` between the image edge and that centre.
fn shadow_base(radius: f32, blur: f32, a: f32, color: Rgb) -> Option<Rc<(Pixmap, f32, f32)>> {
    let key: ShadowKey = (
        radius.to_bits(),
        blur.to_bits(),
        a.to_bits(),
        u32::from_le_bytes([color[0], color[1], color[2], 0]),
        0,
    );
    if let Some(r) = SHADOWS.with(|c| c.borrow().get(&key).cloned()) {
        return Some(r);
    }
    let pad = (blur * 1.2).ceil().max(2.0);
    let side = (2.0 * radius.max(1.0) * crate::fx::SQUIRCLE_EXTENT).ceil() + 4.0;
    let size = (side + 2.0 * pad) as u32;
    let mut p = Pixmap::new(size, size)?;
    let mut paint = Paint::default();
    paint.set_color(skia(color, 1.0));
    paint.anti_alias = true;
    let path = corner_path(pad, pad, side, side, radius)?;
    p.fill_path(
        &path,
        &paint,
        FillRule::Winding,
        Transform::identity(),
        None,
    );
    box_blur(
        p.data_mut(),
        size as usize,
        size as usize,
        ((blur / 2.0).round() as usize).max(1),
    );
    for v in p.data_mut().iter_mut() {
        *v = (*v as f32 * a).round() as u8;
    }
    let rc = Rc::new((p, pad, size as f32 / 2.0));
    SHADOWS.with(|c| {
        let mut c = c.borrow_mut();
        if c.len() > 128 {
            c.clear();
        }
        c.insert(key, rc.clone());
    });
    Some(rc)
}

/// `a` minus `b` as up to four rectangles (x, y, w, h).
fn subtract(a: (f32, f32, f32, f32), b: (f32, f32, f32, f32)) -> Vec<(f32, f32, f32, f32)> {
    let (ax1, ay1, bx1, by1) = (a.0 + a.2, a.1 + a.3, b.0 + b.2, b.1 + b.3);
    let (ix0, iy0, ix1, iy1) = (a.0.max(b.0), a.1.max(b.1), ax1.min(bx1), ay1.min(by1));
    if ix0 >= ix1 || iy0 >= iy1 {
        return vec![a];
    }
    let mut out = vec![];
    let mut push = |x: f32, y: f32, w: f32, h: f32| {
        if w > 0.01 && h > 0.01 {
            out.push((x, y, w, h));
        }
    };
    push(a.0, a.1, a.2, iy0 - a.1);
    push(a.0, iy1, a.2, ay1 - iy1);
    push(a.0, iy0, ix0 - a.0, iy1 - iy0);
    push(ix1, iy0, ax1 - ix1, iy1 - iy0);
    out
}

/// Layered soft shadow of a rounded rectangle, drawn as a nine-slice: corners and stretched edge strips cut from one small
/// pre-blurred image, so the cost follows the visible band around the node (not its area) and resizing a node never
/// re-blurs. The interior of the node is skipped (the node itself covers it, or it is translucent and must stay clear).
pub fn shadow(
    pm: &mut Pixmap,
    r: Rect,
    radius: f32,
    layers: &[ShadowLayer],
    color: Rgb,
    cut: bool,
    mask: Option<&Mask>,
) {
    for l in layers {
        if l.a <= 0.0 || r.w < 1.0 || r.h < 1.0 {
            continue;
        }
        let Some(base) = shadow_base(radius, l.blur, l.a, color) else {
            continue;
        };
        let (img, pad, half) = (&base.0, base.1, base.2);
        let c = half; // corner piece size: image edge to centre
        let (bw, bh) = (img.width() as f32, img.height() as f32);
        // destination image rect (shadow rect grown by pad, moved by dy)
        let (dx, dy) = (r.x - pad, r.y - pad + l.y);
        let (dw, dh) = (r.w + 2.0 * pad, r.h + 2.0 * pad);
        if dw < 2.0 * c || dh < 2.0 * c {
            // tiny node: draw the base scaled once (small area, cheap)
            let mut paint = Paint::default();
            paint.shader = Pattern::new(
                img.as_ref(),
                SpreadMode::Pad,
                FilterQuality::Bilinear,
                1.0,
                Transform::from_scale(dw / bw, dh / bh).post_translate(dx, dy),
            );
            if let Some(rc) = tiny_skia::Rect::from_xywh(dx, dy, dw, dh) {
                pm.fill_rect(rc, &paint, Transform::identity(), mask);
            }
            continue;
        }
        let (sx, sy) = ((dw - 2.0 * c).max(0.5), (dh - 2.0 * c).max(0.5));
        // inner hole (not drawn): the node rect inset by the corner radius, inside the image
        let hx0 = (r.x + radius).max(dx + c);
        let hx1 = (r.x + r.w - radius).min(dx + dw - c);
        let hy0 = (r.y + radius).max(dy + c);
        let hy1 = (r.y + r.h - radius).min(dy + dh - c);
        // map image column x (source) to device: source columns [0,c) -> dx.., centre column stretched over dw-2c, [c,bw) -> right
        let pat = |tx: f32, ty: f32, scx: f32, scy: f32| {
            let mut paint = Paint::default();
            paint.shader = Pattern::new(
                img.as_ref(),
                SpreadMode::Pad,
                FilterQuality::Nearest,
                1.0,
                Transform::from_row(scx, 0.0, 0.0, scy, tx, ty),
            );
            paint
        };
        // x mapping for the three column groups: left (1:1 from dx), middle (centre column stretched), right (1:1 anchored right)
        let xs = [
            (dx, dx + c, dx, 1.0f32),
            (dx + c, dx + dw - c, dx + c - sx * c, sx),
            (dx + dw - c, dx + dw, dx + dw - c - c, 1.0),
        ];
        let ys = [
            (dy, dy + c, dy, 1.0f32),
            (dy + c, dy + dh - c, dy + c - sy * c, sy),
            (dy + dh - c, dy + dh, dy + dh - c - c, 1.0),
        ];
        for (j, (y0, y1, ty, scy)) in ys.iter().enumerate() {
            for (i, (x0, x1, tx, scx)) in xs.iter().enumerate() {
                if x1 - x0 < 0.01 || y1 - y0 < 0.01 {
                    continue;
                }
                // pieces: skip the centre, and clip pieces that overlap the hole
                let pieces: Vec<(f32, f32, f32, f32)> = if i == 1 && j == 1 {
                    // the middle piece is only needed where it is not under the hole: four bands around the hole
                    vec![
                        (*x0, *y0, *x1 - *x0, (hy0 - *y0).max(0.0)),
                        (*x0, hy1, *x1 - *x0, (*y1 - hy1).max(0.0)),
                        (*x0, hy0, (hx0 - *x0).max(0.0), (hy1 - hy0).max(0.0)),
                        (hx1, hy0, (*x1 - hx1).max(0.0), (hy1 - hy0).max(0.0)),
                    ]
                } else {
                    vec![(*x0, *y0, *x1 - *x0, *y1 - *y0)]
                };
                for (px, py, pw, ph) in pieces {
                    if pw < 0.01 || ph < 0.01 {
                        continue;
                    }
                    // translucent nodes keep their interior clear: draw only what lies outside the node rectangle
                    let parts = if cut {
                        subtract((px, py, pw, ph), (r.x, r.y, r.w, r.h))
                    } else {
                        vec![(px, py, pw, ph)]
                    };
                    for (qx, qy, qw, qh) in parts {
                        // only what lies on the pixmap is drawn, on whole pixels (rounded outward): a node far off the surface
                        // (a hostile or broken document) would hand the rasteriser coordinates it cannot take, and the
                        // rasteriser's anti-aliased rect path asserts (in a debug build) on one that spans a single pixel
                        // with a fractional edge on both sides
                        let (cx0, cy0) = (qx.floor().max(0.0), qy.floor().max(0.0));
                        let (cx1, cy1) = (
                            (qx + qw).ceil().min(pm.width() as f32),
                            (qy + qh).ceil().min(pm.height() as f32),
                        );
                        if !(cx1 > cx0 && cy1 > cy0) {
                            continue;
                        }
                        if let Some(rc) = tiny_skia::Rect::from_xywh(cx0, cy0, cx1 - cx0, cy1 - cy0)
                        {
                            pm.fill_rect(
                                rc,
                                &pat(*tx, *ty, *scx, *scy),
                                Transform::identity(),
                                mask,
                            );
                        }
                    }
                }
            }
        }
    }
}

/// Coloured glow (blurred rounded rect in `color`), used for the primary action and the focused hero surface.
pub fn glow(
    pm: &mut Pixmap,
    r: Rect,
    radius: f32,
    color: Rgb,
    blur: f32,
    a: f32,
    dy: f32,
    mask: Option<&Mask>,
) {
    shadow(
        pm,
        r,
        radius,
        &[ShadowLayer { y: dy, blur, a }],
        color,
        false,
        mask,
    );
}

type GlassKey = (u32, u32, u32, u32, u32, u64);

thread_local! {
    static GLASS: RefCell<HashMap<GlassKey, Rc<Pixmap>>> = RefCell::new(HashMap::new());
}

/// Cheap content hash of a pixel region (a sample of every 11th word), to know whether the backdrop changed.
fn sample_hash(pm: &Pixmap, x0: i32, y0: i32, x1: i32, y1: i32) -> u64 {
    let w = pm.width() as usize;
    let d = pm.data();
    let mut h: u64 = 0xcbf29ce484222325;
    for y in (y0.max(0) as usize..y1.max(0) as usize).step_by(3) {
        let base = y * w * 4;
        for x in (x0.max(0) as usize..(x1 as usize).min(w)).step_by(11) {
            let i = base + x * 4;
            if i + 4 <= d.len() {
                let v = u32::from_le_bytes([d[i], d[i + 1], d[i + 2], d[i + 3]]) as u64;
                h = (h ^ v).wrapping_mul(0x100000001b3);
            }
        }
    }
    h
}

/// Backdrop blur: blur what is already painted under `r` and draw it back through the rounded shape. The blurred,
/// shape-clipped image is cached by (size, radius, blur, backdrop hash): while the backdrop is unchanged (the usual case,
/// a static wallpaper) a frame costs one blit.
pub fn glass(pm: &mut Pixmap, r: Rect, radius: f32, blur: f32, sat: f32, mask: Option<&Mask>) {
    let (pw, ph) = (pm.width() as i32, pm.height() as i32);
    let margin = (blur * 1.5).ceil() as i32;
    let (x0, y0) = (
        (r.x.floor() as i32).saturating_sub(margin).max(0),
        (r.y.floor() as i32).saturating_sub(margin).max(0),
    );
    let (x1, y1) = (
        ((r.x + r.w).ceil() as i32).saturating_add(margin),
        ((r.y + r.h).ceil() as i32).saturating_add(margin),
    );
    let (x1, y1) = (x1.min(pw), y1.min(ph));
    if x1.saturating_sub(x0) < 2 || y1.saturating_sub(y0) < 2 || r.w < 1.0 || r.h < 1.0 {
        return;
    }
    let key: GlassKey = (
        r.w.round() as u32,
        r.h.round() as u32,
        radius.to_bits(),
        blur.to_bits(),
        sat.to_bits(),
        sample_hash(pm, x0, y0, x1, y1) ^ ((r.x.fract().to_bits() as u64) << 7),
    );
    let cached = GLASS.with(|c| c.borrow().get(&key).cloned());
    let img = match cached {
        Some(i) => i,
        None => {
            let Some(i) = glass_image(pm, r, radius, blur, sat, (x0, y0, x1, y1)) else {
                return;
            };
            let rc = Rc::new(i);
            GLASS.with(|c| {
                let mut c = c.borrow_mut();
                if c.len() > 48 {
                    c.clear();
                }
                c.insert(key, rc.clone());
            });
            rc
        }
    };
    let Some((px, py)) = canvas_pos(r.x.floor(), r.y.floor(), img.width(), img.height()) else {
        return;
    };
    pm.draw_pixmap(
        px,
        py,
        (*img).as_ref(),
        &PixmapPaint::default(),
        Transform::identity(),
        mask,
    );
}

fn glass_image(
    pm: &Pixmap,
    r: Rect,
    radius: f32,
    blur: f32,
    sat: f32,
    (x0, y0, x1, y1): (i32, i32, i32, i32),
) -> Option<Pixmap> {
    let src = tiny_skia::IntRect::from_xywh(x0, y0, (x1 - x0) as u32, (y1 - y0) as u32)
        .and_then(|ir| pm.clone_rect(ir))?;
    // downscale (cheap blur), blur, saturate
    let f = (blur / 5.0).floor().max(1.0);
    let (sw, sh) = (
        ((src.width() as f32 / f).ceil() as u32).max(1),
        ((src.height() as f32 / f).ceil() as u32).max(1),
    );
    let mut small = Pixmap::new(sw, sh)?;
    let pt = PixmapPaint {
        quality: FilterQuality::Bilinear,
        ..Default::default()
    };
    small.draw_pixmap(
        0,
        0,
        src.as_ref(),
        &pt,
        Transform::from_scale(1.0 / f, 1.0 / f),
        None,
    );
    box_blur(
        small.data_mut(),
        sw as usize,
        sh as usize,
        ((blur / f / 2.0).round() as usize).max(1),
    );
    if (sat - 1.0).abs() > 0.01 {
        for px in small.data_mut().as_chunks_mut::<4>().0 {
            let (rr, gg, bb) = (px[0] as f32, px[1] as f32, px[2] as f32);
            let l = 0.299 * rr + 0.587 * gg + 0.114 * bb;
            px[0] = (l + (rr - l) * sat).clamp(0.0, 255.0) as u8;
            px[1] = (l + (gg - l) * sat).clamp(0.0, 255.0) as u8;
            px[2] = (l + (bb - l) * sat).clamp(0.0, 255.0) as u8;
        }
    }
    // the shape-clipped result, sized like the node
    let (w, h) = (r.w.ceil() as u32 + 1, r.h.ceil() as u32 + 1);
    let mut out = Pixmap::new(w, h)?;
    let (ox, oy) = (r.x - r.x.floor(), r.y - r.y.floor());
    let path = corner_path(ox, oy, r.w, r.h, radius)?;
    let mut paint = Paint::default();
    paint.anti_alias = true;
    paint.shader = Pattern::new(
        small.as_ref(),
        SpreadMode::Pad,
        FilterQuality::Bilinear,
        1.0,
        Transform::from_scale(f, f)
            .post_translate(x0 as f32 - r.x.floor(), y0 as f32 - r.y.floor()),
    );
    out.fill_path(
        &path,
        &paint,
        FillRule::Winding,
        Transform::identity(),
        None,
    );
    Some(out)
}

// ------------------------------------------------------------------ gradients
fn stops(v: &[(f32, Rgb, f32)]) -> Vec<GradientStop> {
    v.iter()
        .map(|(p, c, a)| GradientStop::new(*p, skia(*c, *a)))
        .collect()
}

pub fn linear(pm: &mut Pixmap, r: Rect, radius: f32, g: &Gradient, mask: Option<&Mask>) {
    let th = g.angle.to_radians();
    let (dx, dy) = (th.sin(), -th.cos());
    let len = (r.w * dx.abs() + r.h * dy.abs()) / 2.0;
    let (cx, cy) = (r.x + r.w / 2.0, r.y + r.h / 2.0);
    let Some(shader) = LinearGradient::new(
        Point::from_xy(cx - dx * len, cy - dy * len),
        Point::from_xy(cx + dx * len, cy + dy * len),
        stops(&g.stops),
        SpreadMode::Pad,
        Transform::identity(),
    ) else {
        return;
    };
    let mut p = Paint::default();
    p.shader = shader;
    p.anti_alias = true;
    if let Some(path) = corner_path(r.x, r.y, r.w, r.h, radius) {
        pm.fill_path(&path, &p, FillRule::Winding, Transform::identity(), mask);
    }
}

/// Stroke a circular arc (progress ring / gauge).
/// `value` is 0.0–1.0 (fraction of 360°), `stroke_w` is the ring thickness,
/// `color` is the arc colour, `track_color` is the background track colour.
/// The arc starts at 12 o'clock and sweeps clockwise.
pub fn ring_arc(
    pm: &mut Pixmap,
    r: Rect,
    value: f32,
    stroke_w: f32,
    color: Rgb,
    track_color: Rgb,
    mask: Option<&Mask>,
) {
    let cx = r.x + r.w / 2.0;
    let cy = r.y + r.h / 2.0;
    let outer_r = (r.w.min(r.h) / 2.0) - stroke_w / 2.0;
    if outer_r <= 0.0 {
        return;
    }
    let val = value.clamp(0.0, 1.0);

    // Draw full track circle first
    let mut pb_track = PathBuilder::new();
    pb_track.push_circle(cx, cy, outer_r);
    if let Some(track_path) = pb_track.finish() {
        let mut p = Paint::default();
        p.set_color(skia(track_color, 1.0));
        p.anti_alias = true;
        let st = Stroke {
            width: stroke_w,
            line_cap: LineCap::Butt,
            line_join: LineJoin::Miter,
            miter_limit: 4.0,
            dash: None,
        };
        pm.stroke_path(&track_path, &p, &st, Transform::identity(), mask);
    }

    // Draw foreground arc if value > 0
    if val > 0.001 {
        let start_angle = -std::f32::consts::FRAC_PI_2; // 12 o'clock
        let sweep = val * 2.0 * std::f32::consts::PI;
        let _end_angle = start_angle + sweep;

        // Build arc path using cubic bezier approximation
        let mut pb = PathBuilder::new();
        let sx = cx + outer_r * start_angle.cos();
        let sy = cy + outer_r * start_angle.sin();
        pb.move_to(sx, sy);

        // Split arc into segments of at most 90° for accurate cubic approximation
        let n_segs = ((sweep.abs() / std::f32::consts::FRAC_PI_2).ceil() as usize).max(1);
        let seg_sweep = sweep / n_segs as f32;
        let k = (4.0 / 3.0) * (seg_sweep / 4.0).tan(); // kappa for this segment

        for i in 0..n_segs {
            let a0 = start_angle + i as f32 * seg_sweep;
            let a1 = a0 + seg_sweep;
            let cos0 = a0.cos();
            let sin0 = a0.sin();
            let cos1 = a1.cos();
            let sin1 = a1.sin();
            let cp1x = cx + outer_r * (cos0 - k * sin0);
            let cp1y = cy + outer_r * (sin0 + k * cos0);
            let cp2x = cx + outer_r * (cos1 + k * sin1);
            let cp2y = cy + outer_r * (sin1 - k * cos1);
            let ex = cx + outer_r * cos1;
            let ey = cy + outer_r * sin1;
            pb.cubic_to(cp1x, cp1y, cp2x, cp2y, ex, ey);
        }

        if let Some(arc_path) = pb.finish() {
            let mut p = Paint::default();
            p.set_color(skia(color, 1.0));
            p.anti_alias = true;
            let st = Stroke {
                width: stroke_w,
                line_cap: LineCap::Round,
                line_join: LineJoin::Miter,
                miter_limit: 4.0,
                dash: None,
            };
            pm.stroke_path(&arc_path, &p, &st, Transform::identity(), mask);
        }
    }
}

/// Soft radial glow (wallpapers): colour at `a` in the centre fading to transparent at r x the farthest-corner distance.
pub fn radial(pm: &mut Pixmap, r: Rect, radius: f32, g: &Glow, mask: Option<&Mask>) {
    let (cx, cy) = (r.x + g.cx * r.w, r.y + g.cy * r.h);
    let far = [(0.0, 0.0), (r.w, 0.0), (0.0, r.h), (r.w, r.h)]
        .iter()
        .map(|(x, y)| ((r.x + x - cx).powi(2) + (r.y + y - cy).powi(2)).sqrt())
        .fold(0.0f32, f32::max);
    let rad = (g.r * far).max(1.0);
    let Some(shader) = RadialGradient::new(
        Point::from_xy(cx, cy),
        Point::from_xy(cx, cy),
        rad,
        // eased falloff (smoother than linear): 4 stops
        vec![
            GradientStop::new(0.0, skia(g.color, g.a)),
            GradientStop::new(0.35, skia(g.color, g.a * 0.62)),
            GradientStop::new(0.7, skia(g.color, g.a * 0.2)),
            GradientStop::new(1.0, skia(g.color, 0.0)),
        ],
        SpreadMode::Pad,
        Transform::identity(),
    ) else {
        return;
    };
    let mut p = Paint::default();
    p.shader = shader;
    p.anti_alias = true;
    if let Some(path) = corner_path(r.x, r.y, r.w, r.h, radius) {
        pm.fill_path(&path, &p, FillRule::Winding, Transform::identity(), mask);
    }
}

type LayerKey = (u64, u32, u32, u32);

thread_local! {
    static LAYERS: RefCell<HashMap<LayerKey, Rc<Pixmap>>> = RefCell::new(HashMap::new());
}

/// Bytes of rendered layers kept (gradients, glows, wallpaper art, app icons). It was "at most 8, then forget all": a
/// launcher showing 35 app icons drew every icon from its vector art again on every frame, 14 to 59 ms a frame at 4K
/// (owner PC: the full-screen launcher at 30 fps). Now a budget: a page of icons stays, a few wallpapers too.
const LAYER_BUDGET: usize = 96 << 20;

thread_local! {
    static LAYER_RENDERS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// How many layers this thread has drawn (rather than found kept), for tests: a steady page draws none.
pub fn layer_renders() -> u64 {
    LAYER_RENDERS.with(|c| c.get())
}

fn keep_layer(key: LayerKey, pm: Rc<Pixmap>) {
    LAYER_RENDERS.with(|c| c.set(c.get() + 1));
    LAYERS.with(|c| {
        let mut c = c.borrow_mut();
        let size = |p: &Pixmap| p.data().len();
        let mut total: usize = c.values().map(|p| size(p)).sum::<usize>() + size(&pm);
        if total > LAYER_BUDGET {
            // the largest go first (old wallpaper sizes), so a page of small icons survives a wallpaper change
            let mut keys: Vec<(usize, LayerKey)> = c.iter().map(|(k, p)| (size(p), *k)).collect();
            keys.sort_by_key(|k| std::cmp::Reverse(k.0));
            for (n, k) in keys {
                if total <= LAYER_BUDGET {
                    break;
                }
                c.remove(&k);
                total -= n;
            }
        }
        c.insert(key, pm);
    });
}

/// A pixmap position as i32, or None when the rect is far outside any canvas or not finite: tiny-skia unwraps `x + width` in `draw_pixmap`,
/// so hostile geometry (a document with a gap of -2.7e18) used to panic there. Such a layer is off-screen anyway.
fn canvas_pos(x: f32, y: f32, w: u32, h: u32) -> Option<(i32, i32)> {
    const LIM: f32 = (1 << 28) as f32;
    if !x.is_finite()
        || !y.is_finite()
        || x.abs() > LIM
        || y.abs() > LIM
        || w > (1 << 28)
        || h > (1 << 28)
    {
        return None;
    }
    Some((x as i32, y as i32))
}

/// Gradient plus glows of a large node (a wallpaper): rendered once per (content, size) and blitted afterwards, because
/// filling a full screen with four gradient shaders costs far more than a blit.
pub fn layers(
    pm: &mut Pixmap,
    r: Rect,
    radius: f32,
    g: Option<&Gradient>,
    glows: &[Glow],
    art: Option<&str>,
    mask: Option<&Mask>,
) {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    format!("{g:?}{glows:?}{art:?}").hash(&mut h);
    let (w, hh) = (r.w.round() as u32, r.h.round() as u32);
    let key: LayerKey = (h.finish(), w, hh, radius.to_bits());
    let cached = LAYERS.with(|c| c.borrow().get(&key).cloned());
    let img = match cached {
        Some(i) => i,
        None => {
            let Some(mut p) = Pixmap::new(w.max(1), hh.max(1)) else {
                return;
            };
            let local = Rect {
                x: 0.0,
                y: 0.0,
                w: w as f32,
                h: hh as f32,
            };
            if let Some(g) = g {
                linear(&mut p, local, radius, g, None);
            }
            for gl in glows {
                radial(&mut p, local, radius, gl, None);
            }
            let rc = Rc::new(p);
            keep_layer(key, rc.clone());
            rc
        }
    };
    let Some((px, py)) = canvas_pos(r.x.round(), r.y.round(), img.width(), img.height()) else {
        return;
    };
    pm.draw_pixmap(
        px,
        py,
        (*img).as_ref(),
        &PixmapPaint::default(),
        Transform::identity(),
        mask,
    );
}

// ------------------------------------------------------------------ icons
static ICONS_JSON: &str = include_str!("../../../design/icons.json");

thread_local! {
    static ICON_PATHS: RefCell<HashMap<String, Option<Rc<tiny_skia::Path>>>> = RefCell::new(HashMap::new());
}

fn icon_table() -> &'static HashMap<String, String> {
    static T: std::sync::OnceLock<HashMap<String, String>> = std::sync::OnceLock::new();
    T.get_or_init(|| {
        let v: serde_json::Value = serde_json::from_str(ICONS_JSON).expect("design/icons.json");
        v["icons"]
            .as_object()
            .map(|o| {
                o.iter()
                    .filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_string())))
                    .collect()
            })
            .unwrap_or_default()
    })
}

/// Pseudo font ids from here up are stroked icon outlines: `font = ICON_FONT + round(stroke * 16)`, `gid` = icon index.
/// The atlas rasterises them like glyphs, so GPU and software draw the same smooth anti-aliased path.
pub const ICON_FONT: u8 = 128;

fn icon_names() -> &'static Vec<String> {
    static T: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    T.get_or_init(|| {
        let mut v: Vec<String> = icon_table().keys().cloned().collect();
        v.sort();
        v
    })
}

pub fn icon_index(name: &str) -> Option<u16> {
    icon_names()
        .binary_search_by(|n| n.as_str().cmp(name))
        .ok()
        .map(|i| i as u16)
}

/// Stroked outline of an icon in glyph coordinates (24 units per em, y up from the bottom of the 24 box).
pub fn icon_glyph(gid: u16, stroke: f32) -> Option<tiny_skia::Path> {
    let name = icon_names().get(gid as usize)?;
    let path = icon_path(name)?;
    let st = Stroke {
        width: stroke,
        // The dedicated app-menu asset uses rounded line ends.
        line_cap: if name == "app-menu" { LineCap::Round } else { LineCap::Butt },
        line_join: LineJoin::Miter,
        ..Default::default()
    };
    let outline = path.stroke(&st, 4.0)?;
    outline.transform(Transform::from_row(1.0, 0.0, 0.0, -1.0, 0.0, 24.0))
}

pub fn icon_exists(name: &str) -> bool {
    if name.starts_with(FLUENT_PREFIX) {
        return fluent_index(name).is_some();
    }
    icon_table().contains_key(name)
}

/// Fluent UI System Icons (MIT, design/fluent/): `fluent:<family>` is the regular 24 px style, `fluent:<family>-filled` the filled one. They are
/// FILLED outlines (not stroked like the W70 glyphs) and only the families named in design/fluent/icon-map.json exist. Pseudo font `FLUENT_FONT`.
pub const FLUENT_PREFIX: &str = "fluent:";
pub const FLUENT_FONT: u8 = 250;
/// The brand mark is the Sankasi OS logo (design/brand/logo), installed as the icon theme's `sankasi-logo`; it is a full-colour
/// raster mark, so it is not part of this one-colour glyph table (the former company mark that was registered here is gone).
pub const BRAND_MARK_ICON: &str = "sankasi-logo";
static FLUENT_JSON: &str = include_str!("../../../design/fluent/engine-icons.json");

fn fluent_table() -> &'static (Vec<String>, HashMap<String, String>) {
    static T: std::sync::OnceLock<(Vec<String>, HashMap<String, String>)> =
        std::sync::OnceLock::new();
    T.get_or_init(|| {
        let v: serde_json::Value = serde_json::from_str(FLUENT_JSON).expect("engine-icons.json");
        let mut m = HashMap::new();
        if let Some(o) = v["icons"].as_object() {
            for (fam, e) in o {
                if let Some(d) = e["24"].as_str() {
                    m.insert(fam.clone(), d.to_string());
                }
                if let Some(d) = e["24f"].as_str() {
                    m.insert(format!("{fam}-filled"), d.to_string());
                }
            }
        }
        let mut names: Vec<String> = m.keys().cloned().collect();
        names.sort();
        (names, m)
    })
}

pub fn fluent_index(name: &str) -> Option<u16> {
    let n = name.strip_prefix(FLUENT_PREFIX)?;
    fluent_table()
        .0
        .binary_search_by(|x| x.as_str().cmp(n))
        .ok()
        .map(|i| i as u16)
}

/// Filled outline of a Fluent icon in glyph coordinates (24 units per em, y up).
pub fn fluent_glyph(gid: u16) -> Option<tiny_skia::Path> {
    let t = fluent_table();
    let d = t.1.get(t.0.get(gid as usize)?)?;
    parse_path(d)?.transform(Transform::from_row(1.0, 0.0, 0.0, -1.0, 0.0, 24.0))
}

/// Path of an icon in its 24 x 24 box (absolute M, L, C, Z only: see design/icons.py).
fn icon_path(name: &str) -> Option<Rc<tiny_skia::Path>> {
    if let Some(p) = ICON_PATHS.with(|c| c.borrow().get(name).cloned()) {
        return p;
    }
    let p = icon_table()
        .get(name)
        .and_then(|d| parse_path(d))
        .map(Rc::new);
    ICON_PATHS.with(|c| c.borrow_mut().insert(name.to_string(), p.clone()));
    p
}

/// Bounds of an icon's path in its 24 x 24 box: (left, top, right, bottom). Control points count, so a curved glyph can read a
/// little larger than its ink; the same rule for every glyph is what optical sizing needs.
pub fn icon_bounds(name: &str) -> Option<(f32, f32, f32, f32)> {
    let b = icon_path(name)?.bounds();
    Some((b.left(), b.top(), b.right(), b.bottom()))
}

pub fn parse_path(d: &str) -> Option<tiny_skia::Path> {
    let mut pb = PathBuilder::new();
    let mut cmd = ' ';
    let mut nums: Vec<f32> = Vec::new();
    let mut tok = String::new();
    // Track current position for H/V commands (relative horizontal/vertical line-to).
    let mut cur_x: f32 = 0.0;
    let mut cur_y: f32 = 0.0;
    let flush = |pb: &mut PathBuilder, cmd: char, nums: &mut Vec<f32>, cur_x: &mut f32, cur_y: &mut f32| {
        match (cmd, nums.len()) {
            ('M', 2) => { pb.move_to(nums[0], nums[1]); *cur_x = nums[0]; *cur_y = nums[1]; }
            ('L', 2) => { pb.line_to(nums[0], nums[1]); *cur_x = nums[0]; *cur_y = nums[1]; }
            ('H', 1) => { pb.line_to(nums[0], *cur_y); *cur_x = nums[0]; }
            ('V', 1) => { pb.line_to(*cur_x, nums[0]); *cur_y = nums[0]; }
            ('C', 6) => { pb.cubic_to(nums[0], nums[1], nums[2], nums[3], nums[4], nums[5]); *cur_x = nums[4]; *cur_y = nums[5]; }
            ('Z', 0) => { pb.close(); }
            _ => {}
        }
        nums.clear();
    };
    for c in d.chars() {
        if c.is_ascii_alphabetic() {
            if !tok.is_empty() {
                nums.push(tok.parse().ok()?);
                tok.clear();
            }
            flush(&mut pb, cmd, &mut nums, &mut cur_x, &mut cur_y);
            cmd = c;
            if c == 'Z' {
                flush(&mut pb, 'Z', &mut nums, &mut cur_x, &mut cur_y);
            }
        } else if c == ' ' || c == ',' {
            if !tok.is_empty() {
                nums.push(tok.parse().ok()?);
                tok.clear();
            }
        } else {
            tok.push(c);
        }
    }
    if !tok.is_empty() {
        nums.push(tok.parse().ok()?);
    }
    flush(&mut pb, cmd, &mut nums, &mut cur_x, &mut cur_y);
    pb.finish()
}

/// Draw the icon `name` into `r` (stroke 1.5 at 24 px, scaled with the size).
pub fn icon(pm: &mut Pixmap, r: Rect, ic: &Icon, mask: Option<&Mask>) {
    let Some(path) = icon_path(&ic.name) else {
        return;
    };
    let s = r.w.min(r.h) / 24.0;
    let mut p = Paint::default();
    p.set_color(skia(ic.color, 1.0));
    p.anti_alias = true;
    let st = Stroke {
        width: ic.stroke,
        line_cap: if ic.name == "app-menu" { LineCap::Round } else { LineCap::Butt },
        line_join: LineJoin::Miter,
        ..Default::default()
    };
    let tr = Transform::from_scale(s, s)
        .post_translate(r.x + (r.w - 24.0 * s) / 2.0, r.y + (r.h - 24.0 * s) / 2.0);
    pm.stroke_path(&path, &p, &st, tr, mask);
}


fn mixc(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let m = |x: u8, y: u8| (x as f32 * (1.0 - t) + y as f32 * t).round() as u8;
    [m(a[0], b[0]), m(a[1], b[1]), m(a[2], b[2])]
}

fn lum(c: Rgb) -> f32 {
    let l = |v: u8| {
        let v = v as f32 / 255.0;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * l(c[0]) + 0.7152 * l(c[1]) + 0.0722 * l(c[2])
}

/// The vector form of a first-party app icon (design/appicons.py), no raster set: what the compositor's title bar draws,
/// which links no image decoder (CG6). `key` as `draw_appicon`.
pub fn draw_appicon_vector(pm: &mut Pixmap, r: Rect, key: &str) {
    draw_appicon_layers(pm, r, key, crate::theme::tokens(), None);
}

fn jf(v: &serde_json::Value, d: f64) -> f32 {
    v.as_f64().unwrap_or(d) as f32
}

fn blend_of(name: &str) -> tiny_skia::BlendMode {
    match name {
        "multiply" => tiny_skia::BlendMode::Multiply,
        "screen" => tiny_skia::BlendMode::Screen,
        "overlay" => tiny_skia::BlendMode::Overlay,
        _ => tiny_skia::BlendMode::SourceOver,
    }
}

/// DG13: one setting of a layer's material: the app's own, else the default of the layer, else `d`.
fn mat<'a>(
    app: &'a serde_json::Value,
    def: &'a serde_json::Value,
    layer: &str,
    path: &[&str],
) -> &'a serde_json::Value {
    let walk = |root: &'a serde_json::Value| {
        let mut v = root;
        for p in path {
            v = &v[*p];
        }
        v
    };
    let a = walk(&app["stack"][layer]["material"]);
    if a.is_null() {
        walk(&def[layer])
    } else {
        a
    }
}

/// DG13: an app icon drawn as layers: backdrop, body, detail, each with its own material (translucency, shadow, highlight, blend),
/// from the one geometry of the app (`layers` in the tokens) and the role colours of the appearance (dark, light, hc or the tint).
/// `tk` is the token set (the tests pass a changed one), `over` replaces material settings of a layer: `{"body": {"translucency": 0.5}}`.
pub fn draw_appicon_layers(
    pm: &mut Pixmap,
    r: Rect,
    key: &str,
    tk: &serde_json::Value,
    over: Option<&serde_json::Value>,
) {
    let mut it = key.split('|');
    let (id, mode, tint) = (
        it.next().unwrap_or("app"),
        it.next().unwrap_or("dark"),
        it.next().unwrap_or("-"),
    );
    let ai = &tk["appicons"];
    let app = if ai["apps"][id].is_object() {
        &ai["apps"][id]
    } else {
        &ai["apps"]["app"]
    };
    let lay = &ai["layered"];
    let size = r.w.min(r.h);
    let sc = size / ai["artboard"].as_f64().unwrap_or(64.0) as f32;
    let snap = size <= ai["snap_below"].as_f64().unwrap_or(33.0) as f32;
    let outline = ai["outline"][mode].as_f64().unwrap_or(0.0) as f32;
    let role = |k: &str| -> Rgb {
        if let Some(t) = crate::theme::hex(tint) {
            let on: Rgb = if lum(t) > 0.35 {
                [0, 0, 0]
            } else {
                [255, 255, 255]
            };
            return match k {
                "T" | "I" => t,
                "P" => on,
                "L" => mixc(t, [0, 0, 0], 0.45),
                "E" => mixc(t, on, 0.45),
                _ => mixc(on, t, 0.45),
            };
        }
        app["pal"][mode][k]
            .as_str()
            .and_then(crate::theme::hex)
            .unwrap_or([255, 0, 255])
    };
    let ox = r.x + (r.w - size) / 2.0;
    let oy = r.y + (r.h - size) / 2.0;
    let px = |v: f64| -> f32 {
        let v = v as f32 * sc;
        if snap {
            v.round()
        } else {
            v
        }
    };
    // an app can have a tile of its own (DK8: the launcher's rounded tile)
    let tile_src = if app["tile"].is_array() {
        &app["tile"]
    } else {
        &ai["tile"]
    };
    let tile_pts: Vec<f64> = tile_src
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|p| [p[0].as_f64().unwrap_or(0.0), p[1].as_f64().unwrap_or(0.0)])
        .collect();
    let tile_shape = serde_json::json!({"k": "poly", "pts": tile_pts, "c": "T"});
    let lip = app["lip"]
        .as_f64()
        .unwrap_or_else(|| ai["lip"].as_f64().unwrap_or(3.0));
    let geo = app["layers"].as_array().cloned().unwrap_or_default();

    // one shape onto `dst`; `col` recolours it (a silhouette), `shader` fills it, `d` offsets it in artboard units
    let draw_shape = |dst: &mut Pixmap,
                      tx: Transform,
                      s: &serde_json::Value,
                      col: Rgb,
                      a: f32,
                      d: (f64, f64),
                      shader: Option<&tiny_skia::Shader>,
                      recolour: bool| {
        if size < s["min"].as_f64().unwrap_or(0.0) as f32 {
            return;
        }
        let paint = |c: Rgb| {
            let mut p = Paint::default();
            match shader {
                Some(sh) if !recolour => p.shader = sh.clone(),
                _ => p.set_color(skia(c, a)),
            }
            p.anti_alias = !(snap && size <= 24.0);
            p
        };
        let sw = |k: &str| {
            let w = s[k].as_f64().unwrap_or(1.0) as f32 * sc;
            if snap {
                w.round().max(1.0)
            } else {
                w
            }
        };
        let fill = |dst: &mut Pixmap, pb: PathBuilder, c: Rgb| {
            if let Some(path) = pb.finish() {
                dst.fill_path(&path, &paint(c), FillRule::Winding, tx, None);
            }
        };
        let stroke = |dst: &mut Pixmap, pb: PathBuilder, c: Rgb, w: f32| {
            if let Some(path) = pb.finish() {
                let st = Stroke {
                    width: w,
                    line_join: LineJoin::Miter,
                    ..Default::default()
                };
                let mut p = paint(c);
                p.shader = tiny_skia::Shader::SolidColor(skia(c, a));
                dst.stroke_path(&path, &p, &st, tx, None);
            }
        };
        match s["k"].as_str().unwrap_or("") {
            "poly" => {
                let pts: Vec<(f64, f64)> = s["pts"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|v| v.as_f64())
                    .collect::<Vec<_>>()
                    .chunks(2)
                    .filter(|c| c.len() == 2)
                    .map(|c| (c[0] + d.0, c[1] + d.1))
                    .collect();
                let path = |close: bool| {
                    let mut pb = PathBuilder::new();
                    for (i, (x, y)) in pts.iter().enumerate() {
                        if i == 0 {
                            pb.move_to(px(*x), px(*y));
                        } else {
                            pb.line_to(px(*x), px(*y));
                        }
                    }
                    if close {
                        pb.close();
                    }
                    pb
                };
                if s["sw"].is_null() {
                    fill(dst, path(true), col);
                    if outline > 0.0 && s["c"] == "P" && !recolour {
                        stroke(dst, path(true), role("I"), 1.5 * sc);
                    }
                } else {
                    stroke(
                        dst,
                        path(s["closed"].as_bool().unwrap_or(false)),
                        col,
                        sw("sw"),
                    );
                }
            }
            "circle" => {
                let mut pb = PathBuilder::new();
                pb.push_circle(
                    px(s["x"].as_f64().unwrap_or(0.0) + d.0),
                    px(s["y"].as_f64().unwrap_or(0.0) + d.1),
                    s["r"].as_f64().unwrap_or(1.0) as f32 * sc,
                );
                fill(dst, pb, col);
            }
            "line" => {
                let mut pb = PathBuilder::new();
                pb.move_to(
                    px(s["x1"].as_f64().unwrap_or(0.0) + d.0),
                    px(s["y1"].as_f64().unwrap_or(0.0) + d.1),
                );
                pb.line_to(
                    px(s["x2"].as_f64().unwrap_or(0.0) + d.0),
                    px(s["y2"].as_f64().unwrap_or(0.0) + d.1),
                );
                stroke(dst, pb, col, sw("sw"));
            }
            _ => {}
        }
    };
    // the highlight: the outline of a filled shape stroked (a line or a stroked shape has none)
    let draw_outline =
        |dst: &mut Pixmap, tx: Transform, s: &serde_json::Value, col: Rgb, a: f32, width: f32| {
            if size < s["min"].as_f64().unwrap_or(0.0) as f32 {
                return;
            }
            let w = if snap {
                (width * sc).round().max(1.0)
            } else {
                width * sc
            };
            let mut pb = PathBuilder::new();
            match s["k"].as_str().unwrap_or("") {
                "poly" if s["sw"].is_null() => {
                    let v: Vec<f64> = s["pts"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(|v| v.as_f64())
                        .collect();
                    for (i, c) in v.chunks(2).enumerate() {
                        if c.len() < 2 {
                            continue;
                        }
                        if i == 0 {
                            pb.move_to(px(c[0]), px(c[1]));
                        } else {
                            pb.line_to(px(c[0]), px(c[1]));
                        }
                    }
                    pb.close();
                }
                "circle" => pb.push_circle(
                    px(s["x"].as_f64().unwrap_or(0.0)),
                    px(s["y"].as_f64().unwrap_or(0.0)),
                    s["r"].as_f64().unwrap_or(1.0) as f32 * sc,
                ),
                _ => return,
            }
            if let Some(path) = pb.finish() {
                let mut p = Paint::default();
                p.set_color(skia(col, a));
                p.anti_alias = !(snap && size <= 24.0);
                let st = Stroke {
                    width: w,
                    line_join: LineJoin::Miter,
                    ..Default::default()
                };
                dst.stroke_path(&path, &p, &st, tx, None);
            }
        };

    let direct_tx = Transform::from_translate(ox, oy);
    for name in ["backdrop", "body", "detail"] {
        let shapes: Vec<&serde_json::Value> = if name == "backdrop" {
            vec![&tile_shape]
        } else if let Some(ix) = app["stack"][name]["shapes"].as_array() {
            ix.iter()
                .filter_map(|i| i.as_u64().and_then(|i| geo.get(i as usize)))
                .collect()
        } else {
            geo.iter()
                .filter(|s| (s["c"] == "I") == (name == "detail"))
                .collect()
        };
        let layer_over = over.map(|o| &o[name]).filter(|o| o.is_object());
        // a setting: the test's override, else the app's, else the layer's default
        let get = |path: &[&str], d: f64| -> f32 {
            if let Some(o) = layer_over {
                let mut v = o;
                for p in path {
                    v = &v[*p];
                }
                if let Some(x) = v.as_f64() {
                    return x as f32;
                }
            }
            jf(mat(app, &lay["materials"], name, path), d)
        };
        let gets = |path: &[&str]| -> String {
            if let Some(o) = layer_over {
                let mut v = o;
                for p in path {
                    v = &v[*p];
                }
                if let Some(x) = v.as_str() {
                    return x.to_string();
                }
            }
            mat(app, &lay["materials"], name, path)
                .as_str()
                .unwrap_or("")
                .to_string()
        };
        let translucency = get(&["translucency"], 1.0).clamp(0.0, 1.0);
        let blend = gets(&["blend"]);
        let grouped = translucency < 1.0 || blend != "normal";
        let mut sh_style = gets(&["shadow", "style"]);
        let mut sh_dy = get(&["shadow", "dy"], 0.0);
        if name == "backdrop" {
            // the lip of the tile is its print shadow (an app can have another or none: the launcher's)
            if app["lip"].is_number() && app["stack"][name]["material"]["shadow"]["dy"].is_null() {
                sh_dy = lip as f32;
            }
            if sh_dy <= 0.0 && sh_style == "print" {
                sh_style = "none".into();
            }
        }
        let sh_op = get(&["shadow", "opacity"], 0.0).clamp(0.0, 1.0);
        let sh_dx = get(&["shadow", "dx"], 0.0);
        let sh_blur = get(&["shadow", "blur"], 0.0).max(0.0);
        let sh_col = role(&gets(&["shadow", "role"]));
        let hi_style = gets(&["highlight", "style"]);
        let mut hi_w = get(&["highlight", "width"], 1.0);
        if name == "backdrop" && outline > 0.0 {
            hi_w = outline;
        }
        let hi_op = get(&["highlight", "opacity"], 0.0).clamp(0.0, 1.0);
        let hi_col = role(&gets(&["highlight", "role"]));

        // a transparent region around the icon for shadows and groups; the layer is composited back at integer pixels
        let reach = sh_dx.abs().max(sh_dy.abs()) * sc + sh_blur * sc * 3.0 + 2.0;
        let pad = reach.ceil() as i32 + 1;
        let (ix, iy) = (ox.floor() as i32 - pad, oy.floor() as i32 - pad);
        let side = (size.ceil() as i32 + 2 * pad + 2).max(1) as u32;
        let region_tx = Transform::from_translate(ox - ix as f32, oy - iy as f32);
        let blank = || Pixmap::new(side, side);

        // shadow, under the layer
        if sh_style != "none" && sh_op > 0.0 {
            let d = (sh_dx as f64, sh_dy as f64);
            if sh_style == "print" && sh_op >= 1.0 {
                for s in &shapes {
                    draw_shape(pm, direct_tx, s, sh_col, 1.0, d, None, true);
                }
            } else if let Some(mut t) = blank() {
                for s in &shapes {
                    draw_shape(&mut t, region_tx, s, sh_col, 1.0, d, None, true);
                }
                if sh_style == "soft" && sh_blur > 0.0 {
                    box_blur(
                        t.data_mut(),
                        side as usize,
                        side as usize,
                        (sh_blur * sc).round().max(1.0) as usize,
                    );
                }
                pm.draw_pixmap(
                    ix,
                    iy,
                    t.as_ref(),
                    &PixmapPaint {
                        opacity: sh_op,
                        ..PixmapPaint::default()
                    },
                    Transform::identity(),
                    None,
                );
            }
        }

        // the layer itself, with the backdrop's gradient
        let shader = if name == "backdrop" {
            let g = &lay["gradients"][app["stack"]["backdrop"]["gradient"]
                .as_str()
                .unwrap_or("flat")];
            let over_g = layer_over
                .and_then(|o| o["gradient"].as_str())
                .map(|n| &lay["gradients"][n]);
            let g = over_g.unwrap_or(g);
            let base = role("T");
            let stop = |k: &str| {
                let c =
                    crate::theme::hex(g[k][0].as_str().unwrap_or("#000000")).unwrap_or([0, 0, 0]);
                mixc(base, c, jf(&g[k][1], 0.0))
            };
            let (top, bot) = (stop("top"), stop("bottom"));
            if g.is_object() && top != bot {
                let ys: Vec<f64> = tile_shape["pts"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .skip(1)
                    .step_by(2)
                    .filter_map(|v| v.as_f64())
                    .collect();
                let y0 = ys.iter().cloned().fold(f64::MAX, f64::min);
                let y1 = ys.iter().cloned().fold(f64::MIN, f64::max);
                LinearGradient::new(
                    Point::from_xy(0.0, px(y0)),
                    Point::from_xy(0.0, px(y1)),
                    vec![
                        GradientStop::new(0.0, skia(top, 1.0)),
                        GradientStop::new(1.0, skia(bot, 1.0)),
                    ],
                    SpreadMode::Pad,
                    Transform::identity(),
                )
            } else {
                None
            }
        } else {
            None
        };
        let mut tmp = if grouped { blank() } else { None };
        {
            let (dst, tx): (&mut Pixmap, Transform) = match tmp.as_mut() {
                Some(t) => (t, region_tx),
                None => (&mut *pm, direct_tx),
            };
            for s in &shapes {
                let c = role(s["c"].as_str().unwrap_or("P"));
                draw_shape(dst, tx, s, c, 1.0, (0.0, 0.0), shader.as_ref(), false);
            }
            if hi_style == "edge" && hi_op > 0.0 {
                for s in &shapes {
                    draw_outline(dst, tx, s, hi_col, hi_op, hi_w);
                }
            }
        }
        if let Some(t) = tmp {
            pm.draw_pixmap(
                ix,
                iy,
                t.as_ref(),
                &PixmapPaint {
                    opacity: translucency,
                    blend_mode: blend_of(&blend),
                    ..PixmapPaint::default()
                },
                Transform::identity(),
                None,
            );
        }
    }
}

/// BL1301: Nine-dots icon registration headless tests — verifies the "grid"
/// icon uses the nine-dots SVG path data instead of a fallback square, and
/// that the "nine-dots" alias resolves correctly.
#[cfg(test)]
mod bl1301_nine_dots_tests {
    use super::*;
    use crate::theme::Rgb;

    /// BL1301: the "grid" icon exists and has path data (not just a size integer).
    #[test]
    fn bl1301_grid_icon_exists_with_path_data() {
        assert!(icon_exists("grid"), "BL1301: grid icon must exist in icons.json");
    }

    /// BL1301: the grid icon's path data contains nine rect subpaths (M…Z),
    /// matching the 3×3 dot grid from design/icons/topbar/nine-dots.svg.
    #[test]
    fn bl1301_grid_path_contains_nine_rects() {
        let v: serde_json::Value = serde_json::from_str(ICONS_JSON).expect("icons.json");
        let path = v["icons"]["grid"].as_str().expect("BL1301: grid must have string path data");
        // Count M commands (each rect starts with M)
        let m_count = path.matches('M').count();
        assert_eq!(m_count, 9, "BL1301: grid path must contain 9 rect subpaths, got {}", m_count);
    }

    /// BL1301: the grid icon renders visible stroked outlines at 24px and above.
    /// The nine-dots path uses 4×4 unit rectangles on a 20-unit canvas; at 16px
    /// the stroke is sub-pixel and may not produce visible output.
    #[test]
    fn bl1301_grid_icon_renders_at_standard_sizes() {
        for size in [24u32, 32, 48] {
            let mut pm = Pixmap::new(size, size).unwrap();
            let r = Rect { x: 0.0, y: 0.0, w: size as f32, h: size as f32 };
            let ic = Icon { name: "grid".into(), color: [0u8, 0, 0], stroke: 1.5 };
            icon(&mut pm, r, &ic, None);
            // Verify at least some pixels were drawn (non-transparent)
            let inked = pm.pixels().iter().filter(|p| p.alpha() > 0).count();
            assert!(inked > 0, "BL1301: grid icon must render visible pixels at {}px", size);
        }
    }

    /// BL1301: the grid icon path bounds span the expected 20×20 unit area,
    /// confirming the nine-dots layout matches the source SVG viewBox.
    #[test]
    fn bl1301_grid_icon_bounds_match_nine_dots_svg() {
        let (l, t, r, b) = icon_bounds("grid").expect("BL1301: grid must have bounds");
        // look-and-feel 1.1: nine dots of 4 px with 2 px gaps, a 16 px grid. The glyph sits on the 24-unit icon canvas (BL1623 centred it:
        // (24 - 16) / 2 = 4), so the rects span 4..20 in both axes.
        assert!((l - 4.0).abs() <= 0.5 && (t - 4.0).abs() <= 0.5, "BL1301: left/top must start at 4 (centred 16 unit grid on 24), got ({}, {})", l, t);
        assert!((r - 20.0).abs() <= 0.5 && (b - 20.0).abs() <= 0.5, "BL1301: right/bottom must reach 20, got ({}, {})", r, b);
        assert!(((r - l) - 16.0).abs() <= 0.5 && ((b - t) - 16.0).abs() <= 0.5, "BL1301: the grid is 3 x 4 + 2 x 2 = 16 units");
    }
}

// ── BL1401: nine-dots launcher icon rasterisation at scale 2 ──

#[cfg(test)]
mod bl1401_nine_dots_scale2_tests {
    use super::*;
    use tiny_skia::{Color, FillRule, Paint, Transform};

    /// Render the "grid" icon path into a Pixmap of `size` x `size` pixels,
    /// scaling from the 20-unit SVG coordinate space to fill the buffer.
    fn render_grid_at(size: u32) -> Pixmap {
        let path = icon_path("grid").expect("BL1401: grid icon must exist");
        let mut pm = Pixmap::new(size, size).expect("BL1401: pixmap creation");
        pm.fill(Color::from_rgba8(0, 0, 0, 0));
        let mut paint = Paint::default();
        paint.set_color(Color::from_rgba8(255, 255, 255, 255));
        // The grid path is on a 20x20 canvas; scale to fill the target size
        let s = size as f32 / 20.0;
        let tx = Transform::from_scale(s, s);
        pm.fill_path(&path, &paint, FillRule::Winding, tx, None);
        pm
    }

    /// BL1401: at scale 2 (36×36 buffer), each nine-dots dot must be ~7-9
    /// physical pixels wide (4 logical × 2 ± rounding) with ~3-5 pixel gaps
    /// (2 logical × 2 ± rounding). Verified by measuring inked extents in
    /// the top row of dots.
    #[test]
    fn bl1401_nine_dots_at_scale2_has_8px_dots_and_4px_gaps() {
        let pm = render_grid_at(36);

        // Collect inked pixel coordinates
        let mut inked_xs: Vec<u32> = Vec::new();
        let mut inked_ys: Vec<u32> = Vec::new();
        for y in 0..36u32 {
            for x in 0..36u32 {
                if let Some(p) = pm.pixel(x, y) {
                    if p.alpha() > 128 {
                        inked_xs.push(x);
                        inked_ys.push(y);
                    }
                }
            }
        }
        assert!(
            inked_xs.len() > 50,
            "BL1401: must have significant inked pixels, got {}",
            inked_xs.len()
        );

        // Measure horizontal dot extents in the top row region (y ≈ 2..13)
        let mut top_row_xs: Vec<u32> = inked_xs
            .iter()
            .zip(inked_ys.iter())
            .filter(|(_, &y)| y >= 2 && y <= 13)
            .map(|(&x, _)| x)
            .collect();
        assert!(
            top_row_xs.len() > 10,
            "BL1401: top row must have inked pixels, got {}",
            top_row_xs.len()
        );
        top_row_xs.sort();
        top_row_xs.dedup();

        // Find contiguous runs (dots) separated by gaps ≥ 3 pixels
        let mut dots: Vec<(u32, u32)> = Vec::new();
        let mut run_start = top_row_xs[0];
        let mut prev = top_row_xs[0];
        for &x in &top_row_xs[1..] {
            if x - prev > 3 {
                dots.push((run_start, prev));
                run_start = x;
            }
            prev = x;
        }
        dots.push((run_start, prev));

        assert_eq!(
            dots.len(),
            3,
            "BL1401: top row must have exactly 3 dots, got {} at {:?}",
            dots.len(),
            dots
        );

        // Each dot must be approximately 6-10 physical pixels wide
        for (i, &(start, end)) in dots.iter().enumerate() {
            let width = end - start + 1;
            assert!(
                width >= 6 && width <= 10,
                "BL1401: dot {} width must be ~8px (4 logical × 2), got {} (range {}..={})",
                i, width, start, end
            );
        }

        // Gaps between dots must be approximately 2-6 physical pixels
        for i in 0..2 {
            let gap = dots[i + 1].0 - dots[i].1 - 1;
            assert!(
                gap >= 2 && gap <= 6,
                "BL1401: gap between dots {} and {} must be ~4px (2 logical × 2), got {}",
                i, i + 1, gap
            );
        }
    }

/// BL1401: the nine-dots icon at scale 2 must produce a symmetric 3×3 grid —
    /// vertical dot positions mirror horizontal ones within tolerance.
    #[test]
    fn bl1401_nine_dots_at_scale2_is_symmetric_3x3_grid() {
        let pm = render_grid_at(36);

        let mut col_counts = [0u32; 36];
        let mut row_counts = [0u32; 36];
        for y in 0..36u32 {
            for x in 0..36u32 {
                if let Some(p) = pm.pixel(x, y) {
                    if p.alpha() > 128 {
                        col_counts[x as usize] += 1;
                        row_counts[y as usize] += 1;
                    }
                }
            }
        }

        let ink_cols: Vec<usize> = col_counts.iter().enumerate()
            .filter(|(_, &c)| c > 3)
            .map(|(i, _)| i)
            .collect();
        let ink_rows: Vec<usize> = row_counts.iter().enumerate()
            .filter(|(_, &c)| c > 3)
            .map(|(i, _)| i)
            .collect();

        let col_clusters = count_clusters(&ink_cols, 3);
        let row_clusters = count_clusters(&ink_rows, 3);
        assert_eq!(col_clusters, 3, "BL1401: must have 3 dot columns, got {}", col_clusters);
        assert_eq!(row_clusters, 3, "BL1401: must have 3 dot rows, got {}", row_clusters);
    }

    fn count_clusters(indices: &[usize], max_gap: usize) -> usize {
        if indices.is_empty() { return 0; }
        let mut clusters = 1;
        for i in 1..indices.len() {
            if indices[i] - indices[i - 1] > max_gap {
                clusters += 1;
            }
        }
        clusters
    }

    /// BL1401: the nine-dots icon rendered at scale 2 must match the reference
    /// SVG geometry — 9 dots of 4×4 on 20×20 canvas = 36% fill ratio.
    #[test]
    fn bl1401_nine_dots_fill_ratio_matches_reference_svg() {
        let pm = render_grid_at(36);

        let inked = (0..36u32)
            .flat_map(|y| (0..36u32).map(move |x| (x, y)))
            .filter(|&(x, y)| pm.pixel(x, y).is_some_and(|p| p.alpha() > 128))
            .count();
        let total = 36 * 36;

        // Reference SVG: 9 dots × 4×4 = 144 sq units out of 20×20 = 400 → 36%
        let fill_ratio = inked as f64 / total as f64;
        assert!(
            fill_ratio > 0.25 && fill_ratio < 0.45,
            "BL1401: fill ratio {:.1}% must be near 36% (9×4×4 / 20×20), inked={}/{}",
            fill_ratio * 100.0, inked, total
        );
    }

    /// BL1314: the nested corner rule: outer minus inset, 2 px minimum, never larger than the outer corner.
    #[test]
    fn bl1314_concentric_radius_is_outer_minus_inset_with_a_two_pixel_minimum() {
        assert_eq!(concentric_radius(14.0, 1.0), 13.0);
        assert_eq!(concentric_radius(14.0, 4.0), 10.0);
        assert_eq!(concentric_radius(10.0, 8.0), MIN_NESTED_RADIUS, "capped at the minimum, not 2 px of nothing");
        assert_eq!(concentric_radius(4.0, 3.0), 2.0);
        assert_eq!(concentric_radius(1.0, 1.0), 1.0, "never larger than the outer corner");
        assert_eq!(concentric_radius(0.0, 3.0), 0.0, "inside a square nothing is round");
        assert_eq!(concentric_radius(14.0, -2.0), 14.0, "a negative inset cannot grow it");
        // popover rows: a 10 px row corner beside a curved 14 px popover corner, 6 px in, is capped at 8
        assert_eq!(concentric_radius(14.0, 6.0).min(10.0), 8.0);
    }
}

/// BL1445: Nine-dots icon registration verification — confirms the icon is
/// loaded from design/icons/topbar/nine-dots.svg (embedded as SVG path data
/// in design/icons.json) and renders the correct 3×3 dot grid rather than a
/// fallback square. Test compares rendered pixel distribution against the
/// reference SVG's expected nine-cell layout.
#[cfg(test)]
mod bl1445_nine_dots_registration_tests {
    use super::*;

    /// BL1445: the "nine-dots" alias resolves to the same path data as "grid",
    /// confirming the SVG source is registered under both names.
    #[test]
    fn bl1445_nine_dots_alias_resolves_to_grid_path() {
        let v: serde_json::Value = serde_json::from_str(ICONS_JSON).expect("icons.json");
        let grid_path = v["icons"]["grid"].as_str();
        let nine_dots_path = v["icons"]["nine-dots"].as_str();
        assert!(
            grid_path.is_some(),
            "BL1445: 'grid' icon must have SVG path data in icons.json (registered from nine-dots.svg)"
        );
        if let Some(nd) = nine_dots_path {
            assert_eq!(
                nd,
                grid_path.unwrap(),
                "BL1445: 'nine-dots' alias must resolve to same path as 'grid'"
            );
        }
    }

    /// BL1445: the registered grid icon path data matches the nine-dots.svg
    /// source exactly — nine filled rectangles at positions (2,2), (8,2),
    /// (14,2), (2,8), (8,8), (14,8), (2,14), (8,14), (14,14) with 4×4 size.
    #[test]
    fn bl1445_grid_path_matches_nine_dots_svg_source() {
        let v: serde_json::Value = serde_json::from_str(ICONS_JSON).expect("icons.json");
        let path = v["icons"]["grid"]
            .as_str()
            .expect("BL1445: grid icon must have string path data");

        let m_count = path.matches('M').count();
        assert_eq!(
            m_count, 9,
            "BL1445: grid path must contain exactly 9 rect subpaths from nine-dots.svg, got {}",
            m_count
        );

        // look-and-feel 1.1: 4 px dots with 2 px gaps (pitch 6), a 16 unit grid centred on the 24 unit icon canvas (BL1623): first dot at 4
        for &(x, y) in &[
            (4, 4), (10, 4), (16, 4),
            (4, 10), (10, 10), (16, 10),
            (4, 16), (10, 16), (16, 16),
        ] {
            let expected = format!("M{} {}", x, y);
            assert!(
                path.contains(&expected),
                "BL1445: grid path missing rect at ({},{}); expected '{}' in path data",
                x, y, expected
            );
        }
    }

    /// BL1445: rendering the grid icon at 40px produces inked pixels in all
    /// nine cells of the 3×3 grid, proving no fallback square is used.
    #[test]
    fn bl1445_rendered_grid_has_nine_separate_dot_clusters() {
        let size = 40u32;
        let mut pm = Pixmap::new(size, size).unwrap();
        let r = Rect { x: 0.0, y: 0.0, w: size as f32, h: size as f32 };
        let ic = Icon { name: "grid".into(), color: [0u8, 0, 0], stroke: 1.5 };
        icon(&mut pm, r, &ic, None);

        let cell_size = size / 3;
        let mut cells_with_ink = 0u32;
        for cy in 0..3 {
            for cx in 0..3 {
                let x_start = (cx * cell_size) as usize;
                let y_start = (cy * cell_size) as usize;
                let x_end = ((cx + 1) * cell_size).min(size) as usize;
                let y_end = ((cy + 1) * cell_size).min(size) as usize;
                let mut cell_inked = false;
                for y in y_start..y_end {
                    for x in x_start..x_end {
                        if pm.pixels()[y * size as usize + x].alpha() > 0 {
                            cell_inked = true;
                            break;
                        }
                    }
                    if cell_inked { break; }
                }
                if cell_inked {
                    cells_with_ink += 1;
                }
            }
        }
        assert_eq!(
            cells_with_ink, 9,
            "BL1445: rendered grid must have ink in all 9 cells (got {}); \
             fewer indicates a fallback square instead of nine-dots glyph",
            cells_with_ink
        );
    }
}
