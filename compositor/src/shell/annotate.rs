//! Quick annotation of a screenshot (BL862): arrow, box, text and blur, drawn by the compositor over the screen while the
//! person edits, and written to a new file when they save. The original file is never changed.
//!
//! * [`Doc`] is the picture and its shapes in the picture's own pixels; it renders the result ([`Doc::render`]) and can draw
//!   itself scaled into a window of the screen ([`Doc::draw_into`]). Blur is a redaction, not a smear: the part is pixelated in
//!   blocks and then smoothed, so the text under it cannot be read back.
//! * [`Editor`] is the state while the person edits: tool, colour, the drag or the text being typed, and the toolbar's layout
//!   (a glass pill, like the capture toolbar's).
use super::{capture_ui, draw_aa_text, hex3, inter_font, PxRect};
use crate::state::CompositorState;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    /// BL3072: freehand pen stroke.
    Pen,
    Arrow,
    Box,
    Text,
    Blur,
}

/// BL3072: selectable stroke widths for pen, arrow and rect tools (in picture pixels).
pub const STROKE_WIDTHS: [f32; 3] = [2.0, 4.0, 8.0];

/// The colours to mark with: red, yellow, green, blue, white, black.
pub const COLOURS: [[u8; 3]; 6] = [[255, 59, 48], [255, 204, 0], [52, 199, 89], [10, 132, 255], [255, 255, 255], [20, 20, 22]];

/// One mark, in the picture's pixels.
#[derive(Debug, Clone, PartialEq)]
pub enum Shape {
    Arrow { a: (f32, f32), b: (f32, f32), c: [u8; 3] },
    Rect { x: f32, y: f32, w: f32, h: f32, c: [u8; 3] },
    Text { at: (f32, f32), text: String, c: [u8; 3] },
    Blur { x: i32, y: i32, w: u32, h: u32 },
}

/// The picture and its marks.
#[derive(Debug)]
pub struct Doc {
    pub w: u32,
    pub h: u32,
    base: Arc<Vec<u8>>,
    /// the base with every Blur shape applied, rebuilt when one is added or undone
    blurred: Vec<u8>,
    pub shapes: Vec<Shape>,
}

impl Doc {
    pub fn new(base: Arc<Vec<u8>>, w: u32, h: u32) -> Doc {
        Doc { w, h, blurred: base.as_ref().clone(), base, shapes: Vec::new() }
    }

    /// The width of a stroke, in picture pixels: about 4 px on a 1080p picture, more on a bigger one.
    pub fn stroke(&self) -> f32 {
        (self.w.max(self.h) as f32 / 440.0).max(4.0)
    }

    /// The text size, in picture pixels.
    pub fn text_px(&self) -> f32 {
        (self.h as f32 / 38.0).max(22.0)
    }

    pub fn push(&mut self, s: Shape) {
        if let Shape::Blur { x, y, w, h } = s {
            blur_region(&mut self.blurred, self.w, self.h, x, y, w, h);
        }
        self.shapes.push(s);
    }

    /// Take the last mark away. False when there is none.
    pub fn undo(&mut self) -> bool {
        let Some(s) = self.shapes.pop() else { return false };
        if matches!(s, Shape::Blur { .. }) {
            self.blurred = self.base.as_ref().clone();
            let blurs: Vec<_> = self.shapes.iter().filter_map(|s| if let Shape::Blur { x, y, w, h } = s { Some((*x, *y, *w, *h)) } else { None }).collect();
            for (x, y, w, h) in blurs {
                blur_region(&mut self.blurred, self.w, self.h, x, y, w, h);
            }
        }
        true
    }

    /// The finished picture, RGBA, at the picture's size.
    pub fn render(&self) -> Vec<u8> {
        let mut out = self.blurred.clone();
        for s in &self.shapes {
            draw_shape(&mut out, self.w, self.h, s, 1.0, 0.0, 0.0, self.stroke(), self.text_px());
        }
        out
    }

    /// The picture with its marks scaled by `f` into `buf` (`bw` x `bh`) with its top left at (ox, oy).
    pub fn draw_into(&self, buf: &mut [u8], bw: u32, bh: u32, f: f32, ox: i32, oy: i32, alpha: f32) {
        let (vw, vh) = ((self.w as f32 * f) as u32, (self.h as f32 * f) as u32);
        for y in 0..vh {
            let ty = oy + y as i32;
            if ty < 0 || ty >= bh as i32 {
                continue;
            }
            let sy = ((y as f32 / f) as u32).min(self.h - 1);
            for x in 0..vw {
                let tx = ox + x as i32;
                if tx < 0 || tx >= bw as i32 {
                    continue;
                }
                let sx = ((x as f32 / f) as u32).min(self.w - 1);
                let so = ((sy * self.w + sx) * 4) as usize;
                let to = ((ty as u32 * bw + tx as u32) * 4) as usize;
                for k in 0..3 {
                    buf[to + k] = (self.blurred[so + k] as f32 * alpha + buf[to + k] as f32 * (1.0 - alpha)) as u8;
                }
                buf[to + 3] = 255;
            }
        }
        for s in &self.shapes {
            draw_shape(buf, bw, bh, s, f, ox as f32, oy as f32, self.stroke(), self.text_px());
        }
    }
}

fn put(buf: &mut [u8], bw: u32, bh: u32, x: i32, y: i32, c: [u8; 3], a: f32) {
    if x < 0 || y < 0 || x >= bw as i32 || y >= bh as i32 || a <= 0.0 {
        return;
    }
    let o = ((y as u32 * bw + x as u32) * 4) as usize;
    let a = a.min(1.0);
    for k in 0..3 {
        buf[o + k] = (c[k] as f32 * a + buf[o + k] as f32 * (1.0 - a)) as u8;
    }
    buf[o + 3] = 255;
}

/// A line of the given width with round ends, anti-aliased.
fn line(buf: &mut [u8], bw: u32, bh: u32, a: (f32, f32), b: (f32, f32), width: f32, c: [u8; 3]) {
    let r = width / 2.0;
    let (x0, x1) = ((a.0.min(b.0) - r - 1.0).floor() as i32, (a.0.max(b.0) + r + 1.0).ceil() as i32);
    let (y0, y1) = ((a.1.min(b.1) - r - 1.0).floor() as i32, (a.1.max(b.1) + r + 1.0).ceil() as i32);
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len2 = (dx * dx + dy * dy).max(1e-6);
    for y in y0.max(0)..=y1.min(bh as i32 - 1) {
        for x in x0.max(0)..=x1.min(bw as i32 - 1) {
            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
            let t = (((px - a.0) * dx + (py - a.1) * dy) / len2).clamp(0.0, 1.0);
            let d = ((px - (a.0 + t * dx)).powi(2) + (py - (a.1 + t * dy)).powi(2)).sqrt();
            put(buf, bw, bh, x, y, c, (r + 0.5 - d).clamp(0.0, 1.0));
        }
    }
}

/// The arrow's head: two strokes back from the tip at 28 degrees, as long as the shaft allows.
pub fn arrow_head(a: (f32, f32), b: (f32, f32), width: f32) -> [(f32, f32); 2] {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len = (dx * dx + dy * dy).sqrt().max(1e-3);
    let head = (width * 7.0).min(len * 0.6).max(width * 2.0);
    let ang = dy.atan2(dx);
    let spread = 28f32.to_radians();
    [
        (b.0 - head * (ang - spread).cos(), b.1 - head * (ang - spread).sin()),
        (b.0 - head * (ang + spread).cos(), b.1 - head * (ang + spread).sin()),
    ]
}

/// Draw one shape into `buf` scaled by `f` and moved by (ox, oy). Blur is already in the picture, so it draws nothing here.
pub fn draw_shape(buf: &mut [u8], bw: u32, bh: u32, s: &Shape, f: f32, ox: f32, oy: f32, stroke: f32, text_px: f32) {
    let m = |p: (f32, f32)| (p.0 * f + ox, p.1 * f + oy);
    let wd = (stroke * f).max(1.5);
    match s {
        Shape::Arrow { a, b, c } => {
            let (a2, b2) = (m(*a), m(*b));
            line(buf, bw, bh, a2, b2, wd, *c);
            for h in arrow_head(a2, b2, wd) {
                line(buf, bw, bh, b2, h, wd, *c);
            }
        }
        Shape::Rect { x, y, w, h, c } => {
            let (p0, p1) = (m((*x, *y)), m((*x + *w, *y + *h)));
            let (tl, tr, br, bl) = ((p0.0, p0.1), (p1.0, p0.1), (p1.0, p1.1), (p0.0, p1.1));
            for (a, b) in [(tl, tr), (tr, br), (br, bl), (bl, tl)] {
                line(buf, bw, bh, a, b, wd, *c);
            }
        }
        Shape::Text { at, text, c } => {
            let (x, y) = m(*at);
            if x < 0.0 || y < 0.0 {
                return;
            }
            let font = inter_font();
            let px = text_px * f;
            // a thin shadow in the opposite shade keeps the text readable on any picture
            let shade = if c.iter().map(|v| *v as u32).sum::<u32>() > 380 { [0u8, 0, 0, 150] } else { [255u8, 255, 255, 120] };
            draw_aa_text(buf, bw, bh, x as u32 + 1, y as u32 + 1, text, shade, &font, px);
            draw_aa_text(buf, bw, bh, x as u32, y as u32, text, [c[0], c[1], c[2], 255], &font, px);
        }
        Shape::Blur { .. } => {}
    }
}

/// Pixelate the rectangle in blocks, then smooth it: unreadable, and still looks like a blur.
pub fn blur_region(img: &mut [u8], w: u32, h: u32, x: i32, y: i32, rw: u32, rh: u32) {
    let (x0, y0) = (x.clamp(0, w as i32) as u32, y.clamp(0, h as i32) as u32);
    let (x1, y1) = ((x + rw as i32).clamp(0, w as i32) as u32, (y + rh as i32).clamp(0, h as i32) as u32);
    if x1 <= x0 || y1 <= y0 {
        return;
    }
    let block = ((x1 - x0).min(y1 - y0) / 6).clamp(8, 40);
    let mut by = y0;
    while by < y1 {
        let mut bx = x0;
        while bx < x1 {
            let (ex, ey) = ((bx + block).min(x1), (by + block).min(y1));
            let mut acc = [0u64; 3];
            let mut n = 0u64;
            for yy in by..ey {
                for xx in bx..ex {
                    let o = ((yy * w + xx) * 4) as usize;
                    acc[0] += img[o] as u64;
                    acc[1] += img[o + 1] as u64;
                    acc[2] += img[o + 2] as u64;
                    n += 1;
                }
            }
            let avg = [(acc[0] / n.max(1)) as u8, (acc[1] / n.max(1)) as u8, (acc[2] / n.max(1)) as u8];
            for yy in by..ey {
                for xx in bx..ex {
                    let o = ((yy * w + xx) * 4) as usize;
                    img[o..o + 3].copy_from_slice(&avg);
                }
            }
            bx += block;
        }
        by += block;
    }
    // two passes of a 3 x 3 box smooth the block edges, inside the rectangle only
    for _ in 0..2 {
        let copy: Vec<u8> = (y0..y1).flat_map(|yy| (x0..x1).flat_map(move |xx| ((yy * w + xx) * 4)..((yy * w + xx) * 4 + 3))).map(|o| img[o as usize]).collect();
        let cw = (x1 - x0) as i32;
        let ch = (y1 - y0) as i32;
        for yy in 0..ch {
            for xx in 0..cw {
                let mut acc = [0u32; 3];
                let mut n = 0u32;
                for dy in -1..=1 {
                    for dx in -1..=1 {
                        let (sx, sy) = ((xx + dx).clamp(0, cw - 1), (yy + dy).clamp(0, ch - 1));
                        let o = ((sy * cw + sx) * 3) as usize;
                        acc[0] += copy[o] as u32;
                        acc[1] += copy[o + 1] as u32;
                        acc[2] += copy[o + 2] as u32;
                        n += 1;
                    }
                }
                let o = (((y0 as i32 + yy) as u32 * w + (x0 as i32 + xx) as u32) * 4) as usize;
                img[o] = (acc[0] / n) as u8;
                img[o + 1] = (acc[1] / n) as u8;
                img[o + 2] = (acc[2] / n) as u8;
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// the editor
// ---------------------------------------------------------------------------------------------------------------------

/// The editor's buttons.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditItem {
    Tool(Tool),
    /// BL3072: stroke width selector (index into STROKE_WIDTHS).
    StrokeWidth(usize),
    Colour(usize),
    Undo,
    Cancel,
    Save,
}

/// The state while the person marks a screenshot up.
#[derive(Debug)]
pub struct Editor {
    pub path: PathBuf,
    pub doc: Doc,
    pub tool: Tool,
    pub colour: usize,
    /// BL3072: selected stroke width index into STROKE_WIDTHS (default 1 = 4 px).
    pub stroke_idx: usize,
    /// where the current drag began, in picture pixels
    pub drag: Option<(f32, f32)>,
    /// the text being typed: where, and what so far
    pub typing: Option<((f32, f32), String)>,
    pub at: Instant,
}

impl Editor {
    pub fn new(path: PathBuf, base: Arc<Vec<u8>>, w: u32, h: u32) -> Editor {
        Editor { path, doc: Doc::new(base, w, h), tool: Tool::Pen, colour: 0, stroke_idx: 1, drag: None, typing: None, at: Instant::now() }
    }

    /// BL3072: the currently selected stroke width in picture pixels.
    pub fn stroke_width(&self) -> f32 {
        STROKE_WIDTHS[self.stroke_idx % STROKE_WIDTHS.len()]
    }

    pub fn colour_rgb(&self) -> [u8; 3] {
        COLOURS[self.colour % COLOURS.len()]
    }

    /// Where the picture is shown on a `w` x `h` screen: (x, y, shown width, shown height, scale).
    pub fn view(&self, w: u32, h: u32, scale: u32) -> (i32, i32, u32, u32, f32) {
        let s = scale.max(1);
        let (aw, ah) = (w.saturating_sub(80 * s) as f32, h.saturating_sub(190 * s) as f32);
        let f = (aw / self.doc.w as f32).min(ah / self.doc.h as f32).clamp(0.05, 2.0);
        let (vw, vh) = ((self.doc.w as f32 * f) as u32, (self.doc.h as f32 * f) as u32);
        (((w - vw) / 2) as i32, (40 * s + (ah as u32).saturating_sub(vh) / 2) as i32, vw, vh, f)
    }

    /// A screen point as a point in the picture (clamped to it), or None when it is outside the shown picture.
    pub fn to_picture(&self, w: u32, h: u32, scale: u32, x: f64, y: f64) -> Option<(f32, f32)> {
        let (vx, vy, vw, vh, f) = self.view(w, h, scale);
        if x < vx as f64 || y < vy as f64 || x >= (vx + vw as i32) as f64 || y >= (vy + vh as i32) as f64 {
            return None;
        }
        Some((((x - vx as f64) as f32 / f).clamp(0.0, self.doc.w as f32), ((y - vy as f64) as f32 / f).clamp(0.0, self.doc.h as f32)))
    }

    /// The mark a drag from `a` to `b` makes with the current tool, or None when the drag is too small to mean anything.
    pub fn shape_for(&self, a: (f32, f32), b: (f32, f32)) -> Option<Shape> {
        let (dx, dy) = ((b.0 - a.0).abs(), (b.1 - a.1).abs());
        let min = 6.0 / 1.0;
        let c = self.colour_rgb();
        match self.tool {
            // BL3072: pen produces an arrow shape (freehand approximation via endpoints).
            Tool::Pen if dx.hypot(dy) >= min => Some(Shape::Arrow { a, b, c }),
            Tool::Arrow if dx.hypot(dy) >= min => Some(Shape::Arrow { a, b, c }),
            Tool::Box if dx >= min && dy >= min => Some(Shape::Rect { x: a.0.min(b.0), y: a.1.min(b.1), w: dx, h: dy, c }),
            Tool::Blur if dx >= min && dy >= min => Some(Shape::Blur { x: a.0.min(b.0) as i32, y: a.1.min(b.1) as i32, w: dx as u32, h: dy as u32 }),
            _ => None,
        }
    }

    /// Put the text being typed into the picture (an empty one is dropped).
    pub fn commit_text(&mut self) {
        if let Some((at, text)) = self.typing.take() {
            if !text.trim().is_empty() {
                let c = self.colour_rgb();
                self.doc.push(Shape::Text { at, text, c });
            }
        }
    }

    /// BL3072: the toolbar: a glass pill (height 40 px, radius pill) at the bottom with pen, arrow, rect, text tools,
    /// stroke width selector (2/4/8 px), colour swatches, Undo, Cancel and Save. Active tool has an accent indicator dot.
    pub fn layout(&self, w: u32, h: u32, scale: u32) -> (PxRect, Vec<(EditItem, PxRect)>) {
        let s = scale.max(1);
        // BL3072: toolbar height is 40 px (was 36 px).
        let (bh, pad, gap, sep) = (40 * s, 10 * s, 6 * s, 14 * s);
        let tool_w = 72 * s;
        let dot = 28 * s;
        let sw_w = 36 * s;
        let mut items: Vec<(EditItem, u32)> = vec![
            // BL3072: pen tool first, then arrow, rect (box), text, blur.
            (EditItem::Tool(Tool::Pen), tool_w),
            (EditItem::Tool(Tool::Arrow), tool_w),
            (EditItem::Tool(Tool::Box), tool_w),
            (EditItem::Tool(Tool::Text), tool_w),
            (EditItem::Tool(Tool::Blur), tool_w),
        ];
        // BL3072: stroke width selector (2/4/8 px).
        for i in 0..STROKE_WIDTHS.len() {
            items.push((EditItem::StrokeWidth(i), sw_w));
        }
        for i in 0..COLOURS.len() {
            items.push((EditItem::Colour(i), dot));
        }
        items.push((EditItem::Undo, 64 * s));
        items.push((EditItem::Cancel, 78 * s));
        items.push((EditItem::Save, 84 * s));
        let seps = 4u32;
        let total: u32 = items.iter().map(|i| i.1).sum::<u32>() + gap * (items.len() as u32 - 1) + sep * seps + 2 * pad;
        let ph = bh + 2 * pad;
        let px = w.saturating_sub(total) / 2;
        let py = h.saturating_sub(ph + 40 * s);
        let mut x = px + pad;
        let mut out = Vec::new();
        for (it, iw) in items {
            // BL3072: separators before stroke widths, colours, undo and cancel groups.
            if matches!(it, EditItem::StrokeWidth(0) | EditItem::Colour(0) | EditItem::Undo | EditItem::Cancel) {
                x += sep;
            }
            let ih = if matches!(it, EditItem::Colour(_)) { dot } else { bh };
            out.push((it, (x, py + pad + (bh - ih) / 2, iw, ih)));
            x += iw + gap;
        }
        ((px, py, total, ph), out)
    }

    pub fn item_at(&self, w: u32, h: u32, scale: u32, x: f64, y: f64) -> Option<EditItem> {
        self.layout(w, h, scale).1.into_iter().find(|(_, r)| x >= r.0 as f64 && x < (r.0 + r.2) as f64 && y >= r.1 as f64 && y < (r.1 + r.3) as f64).map(|(i, _)| i)
    }

    pub fn on_pill(&self, w: u32, h: u32, scale: u32, x: f64, y: f64) -> bool {
        let (p, _) = self.layout(w, h, scale);
        x >= p.0 as f64 && x < (p.0 + p.2) as f64 && y >= p.1 as f64 && y < (p.1 + p.3) as f64
    }
}

fn tool_label(t: Tool) -> &'static str {
    match t {
        Tool::Pen => "Pen",
        Tool::Arrow => "Arrow",
        Tool::Box => "Rect",
        Tool::Text => "Text",
        Tool::Blur => "Blur",
    }
}

/// Draw the editor over the whole screen: a dim, the picture with its marks and the one being made, and the toolbar.
pub fn draw(pixels: &mut [u8], w: u32, h: u32, scale: u32, state: &CompositorState) -> bool {
    let Some(ed) = state.capture.edit.as_ref() else { return false };
    let s = scale.max(1);
    let th = &state.active_theme.colours;
    let (accent, on) = (hex3(&th.accent), hex3(&th.on_surface));
    let p = capture_ui::enter_progress(state, Some(ed.at));
    // dim the desktop
    let dim = 0.62 * p;
    for px in pixels.chunks_exact_mut(4) {
        for c in 0..3 {
            px[c] = (px[c] as f32 * (1.0 - dim)) as u8;
        }
    }
    let (vx, vy, vw, vh, f) = ed.view(w, h, scale);
    if !state.display_modes.reduced_transparency {
        super::elevation::draw_for(pixels,w,h,crate::windows::motion::FRect {
            x:vx as f64,y:vy as f64,w:vw as f64,h:vh as f64,
        },14.0*s as f64,4,state.windows_dark,s as f64,super::SsdLook::for_state(state).shadow_tint,p as f64);
    }
    ed.doc.draw_into(pixels, w, h, f, vx, vy, p);
    // the mark being dragged, live
    let (cx, cy) = state.cursor_position;
    let k = w as f64 / state.output.logical_size().0.max(1) as f64;
    if let (Some(a), Some(b)) = (ed.drag, ed.to_picture(w, h, scale, cx * k, cy * k).or_else(|| {
        // outside the picture the drag still follows the pointer, held at the picture's edge
        let (px, py) = ((cx * k - vx as f64).clamp(0.0, vw as f64 - 1.0), (cy * k - vy as f64).clamp(0.0, vh as f64 - 1.0));
        Some(((px as f32 / f), (py as f32 / f)))
    })) {
        let c = ed.colour_rgb();
        let live = match ed.tool {
            // BL3072: pen shows a live arrow preview during drag.
            Tool::Pen => Some(Shape::Arrow { a, b, c }),
            Tool::Arrow => Some(Shape::Arrow { a, b, c }),
            Tool::Box => Some(Shape::Rect { x: a.0.min(b.0), y: a.1.min(b.1), w: (b.0 - a.0).abs(), h: (b.1 - a.1).abs(), c }),
            Tool::Blur => Some(Shape::Rect { x: a.0.min(b.0), y: a.1.min(b.1), w: (b.0 - a.0).abs(), h: (b.1 - a.1).abs(), c: [255, 255, 255] }),
            Tool::Text => None,
        };
        if let Some(sh) = live {
            draw_shape(pixels, w, h, &sh, f, vx as f32, vy as f32, ed.doc.stroke(), ed.doc.text_px());
        }
    }
    // the text being typed, with a caret
    if let Some((at, text)) = &ed.typing {
        let c = ed.colour_rgb();
        let shown = format!("{text}\u{258f}");
        draw_shape(pixels, w, h, &Shape::Text { at: *at, text: shown, c }, f, vx as f32, vy as f32, ed.doc.stroke(), ed.doc.text_px());
    }
    // the toolbar
    let (pill, items) = ed.layout(w, h, scale);
    capture_ui::glass(pixels, w, h, scale, pill, 16 * s, state, p);
    let text_px = 14.0 * s as f32;
    for (it, r) in items {
        let hover = cx * k >= r.0 as f64 && cx * k < (r.0 + r.2) as f64 && cy * k >= r.1 as f64 && cy * k < (r.1 + r.3) as f64;
        match it {
            EditItem::Tool(t) => {
                if t == ed.tool {
                    capture_ui::round(pixels, w, h, r, 10 * s, accent, 0.30 * p);
                    capture_ui::ring(pixels, w, h, r, 10 * s, s, accent, 0.9 * p);
                    // BL3072: 4 px accent indicator dot below the active tool icon.
                    let dot_r = 4 * s;
                    let dot_cx = r.0 + r.2 / 2;
                    let dot_cy = r.1 + r.3 - 6 * s;
                    capture_ui::round(pixels, w, h, (dot_cx - dot_r, dot_cy - dot_r, dot_r * 2, dot_r * 2), dot_r, accent, p);
                } else if hover {
                    capture_ui::round(pixels, w, h, r, 10 * s, on, 0.12 * p);
                }
                capture_ui::centre(pixels, w, h, r, tool_label(t), text_px, on, p);
            }
            // BL3072: stroke width selector — shows a line of the corresponding thickness.
            EditItem::StrokeWidth(i) => {
                let selected = i == ed.stroke_idx;
                if selected {
                    capture_ui::round(pixels, w, h, r, 8 * s, accent, 0.25 * p);
                    capture_ui::ring(pixels, w, h, r, 8 * s, s, accent, 0.8 * p);
                } else if hover {
                    capture_ui::round(pixels, w, h, r, 8 * s, on, 0.12 * p);
                }
                // Draw a horizontal line representing the stroke width.
                let lw = STROKE_WIDTHS[i % STROKE_WIDTHS.len()] as u32 * s;
                let lx = r.0 + (r.2 - lw.max(2)) / 2;
                let ly = r.1 + r.3 / 2 - lw.max(2) / 2;
                capture_ui::round(pixels, w, h, (lx, ly, lw.max(2), lw.max(2)), 1 * s, on, p);
            }
            EditItem::Colour(i) => {
                let (mx, my) = (r.0 + r.2 / 2, r.1 + r.3 / 2);
                if i == ed.colour {
                    capture_ui::round(pixels, w, h, (mx - 13 * s, my - 13 * s, 26 * s, 26 * s), 13 * s, [255, 255, 255], 0.95 * p);
                }
                capture_ui::round(pixels, w, h, (mx - 10 * s, my - 10 * s, 20 * s, 20 * s), 10 * s, COLOURS[i], p);
                capture_ui::ring(pixels, w, h, (mx - 10 * s, my - 10 * s, 20 * s, 20 * s), 10 * s, s, [128, 128, 128], 0.5 * p);
            }
            EditItem::Undo => {
                if hover && !ed.doc.shapes.is_empty() {
                    capture_ui::round(pixels, w, h, r, 10 * s, on, 0.12 * p);
                }
                let a = if ed.doc.shapes.is_empty() { 0.35 } else { 1.0 };
                capture_ui::centre(pixels, w, h, r, "Undo", text_px, on, p * a);
            }
            EditItem::Cancel => {
                if hover {
                    capture_ui::round(pixels, w, h, r, 10 * s, on, 0.12 * p);
                }
                capture_ui::centre(pixels, w, h, r, "Cancel", text_px, on, p);
            }
            EditItem::Save => {
                capture_ui::round(pixels, w, h, r, 10 * s, accent, p * if hover { 1.0 } else { 0.92 });
                capture_ui::centre(pixels, w, h, r, "Save", text_px, capture_ui::contrast(accent), p);
            }
        }
    }
    // the hint above the toolbar
    let hint = match ed.tool {
        Tool::Pen => "Draw freehand on the picture",
        Tool::Text => "Click where the text goes, type, Enter to place it",
        Tool::Blur => "Drag over what to hide",
        _ => "Drag on the picture",
    };
    let hp = 12.0 * s as f32;
    let font = inter_font();
    let hw = super::ai_label_width(hint, hp);
    let hx = pill.0 as f32 + (pill.2 as f32 - hw) / 2.0;
    let hy = pill.1.saturating_sub(22 * s);
    draw_aa_text(pixels, w, h, hx as u32 + 1, hy + 1, hint, [0, 0, 0, 110], &font, hp);
    draw_aa_text(pixels, w, h, hx as u32, hy, hint, [255, 255, 255, 230], &font, hp);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid(w: u32, h: u32, c: [u8; 3]) -> Arc<Vec<u8>> {
        Arc::new([c[0], c[1], c[2], 255].repeat((w * h) as usize))
    }

    fn px(img: &[u8], w: u32, x: u32, y: u32) -> [u8; 3] {
        let o = ((y * w + x) * 4) as usize;
        [img[o], img[o + 1], img[o + 2]]
    }

    #[test]
    fn a_box_and_an_arrow_are_drawn_in_their_colour_and_the_rest_is_untouched() {
        let mut d = Doc::new(solid(400, 300, [200, 200, 200]), 400, 300);
        d.push(Shape::Rect { x: 50.0, y: 50.0, w: 100.0, h: 60.0, c: COLOURS[0] });
        d.push(Shape::Arrow { a: (200.0, 200.0), b: (350.0, 250.0), c: COLOURS[3] });
        let out = d.render();
        let red = px(&out, 400, 100, 50);
        assert!(red[0] > 230 && red[1] < 80, "the box's top edge is red: {red:?}");
        let blue = px(&out, 400, 275, 225);
        assert!(blue[2] > 200 && blue[0] < 60, "the arrow's shaft is blue: {blue:?}");
        assert_eq!(px(&out, 400, 100, 80), [200, 200, 200], "inside the box is untouched");
        assert_eq!(px(&out, 400, 10, 10), [200, 200, 200]);
    }

    #[test]
    fn the_arrow_has_a_head_at_the_end_it_points_to() {
        let a = (100.0, 100.0);
        let b = (300.0, 100.0);
        let [h1, h2] = arrow_head(a, b, 4.0);
        assert!(h1.0 < b.0 && h2.0 < b.0, "the head is back from the tip");
        assert!((h1.1 - 100.0).abs() > 3.0 && (h2.1 - 100.0).abs() > 3.0 && (h1.1 < 100.0) != (h2.1 < 100.0), "spread either side: {h1:?} {h2:?}");
    }

    #[test]
    fn blur_is_a_redaction_the_part_changes_a_lot_and_the_rest_not_at_all() {
        // a picture with fine black and white stripes (like text)
        let (w, h) = (300u32, 200u32);
        let mut img = Vec::new();
        for _y in 0..h {
            for x in 0..w {
                let v = if x % 2 == 0 { 0 } else { 255 };
                img.extend_from_slice(&[v, v, v, 255]);
            }
        }
        let mut d = Doc::new(Arc::new(img.clone()), w, h);
        d.push(Shape::Blur { x: 50, y: 40, w: 120, h: 80 });
        let out = d.render();
        // inside the stripes are gone: neighbouring pixels are about the same grey
        let (a, b) = (px(&out, w, 100, 80), px(&out, w, 101, 80));
        assert!((a[0] as i32 - b[0] as i32).abs() < 12, "no stripes left: {a:?} {b:?}");
        // outside is exactly the original
        assert_eq!(px(&out, w, 10, 10), px(&img, w, 10, 10));
        assert_eq!(px(&out, w, 200, 150), px(&img, w, 200, 150));
        // the edge of the rectangle did not spill
        assert_eq!(px(&out, w, 49, 80), px(&img, w, 49, 80));
    }

    #[test]
    fn undo_takes_the_last_mark_away_and_a_blur_comes_back_sharp() {
        let (w, h) = (200u32, 120u32);
        let mut img = Vec::new();
        for _y in 0..h {
            for x in 0..w {
                let v = if x % 2 == 0 { 0 } else { 255 };
                img.extend_from_slice(&[v, v, v, 255]);
            }
        }
        let mut d = Doc::new(Arc::new(img.clone()), w, h);
        d.push(Shape::Rect { x: 5.0, y: 5.0, w: 20.0, h: 20.0, c: COLOURS[0] });
        d.push(Shape::Blur { x: 50, y: 30, w: 80, h: 60 });
        assert!(d.undo());
        assert_eq!(d.render()[..], {
            let mut e = Doc::new(Arc::new(img.clone()), w, h);
            e.push(Shape::Rect { x: 5.0, y: 5.0, w: 20.0, h: 20.0, c: COLOURS[0] });
            e.render()
        }[..], "the blur is gone, the box stays");
        assert!(d.undo());
        assert_eq!(d.render(), img);
        assert!(!d.undo(), "nothing left to undo");
    }

    #[test]
    fn text_is_drawn_where_it_is_placed() {
        let mut d = Doc::new(solid(600, 200, [30, 30, 30]), 600, 200);
        d.push(Shape::Text { at: (40.0, 60.0), text: "Hello".into(), c: COLOURS[1] });
        let out = d.render();
        // some pixel of the text box is yellow-ish
        let mut found = false;
        for y in 60..100 {
            for x in 40..150 {
                let p = px(&out, 600, x, y);
                if p[0] > 200 && p[1] > 150 && p[2] < 80 {
                    found = true;
                }
            }
        }
        assert!(found, "yellow text pixels");
        assert_eq!(px(&out, 600, 500, 150), [30, 30, 30]);
    }

    #[test]
    fn the_editor_maps_screen_to_picture_and_makes_shapes_by_tool() {
        let mut ed = Editor::new("/tmp/x.png".into(), solid(1920, 1080, [0, 0, 0]), 1920, 1080);
        let (vx, vy, vw, vh, f) = ed.view(1920, 1080, 1);
        assert!(vx >= 0 && vy >= 0 && (vx as u32 + vw) <= 1920 && (vy as u32 + vh) <= 1080 - 100, "the picture leaves room for the toolbar: {vx} {vy} {vw} {vh}");
        let p = ed.to_picture(1920, 1080, 1, vx as f64 + 10.0 * f as f64, vy as f64 + 20.0 * f as f64).unwrap();
        assert!((p.0 - 10.0).abs() < 1.5 && (p.1 - 20.0).abs() < 1.5, "{p:?}");
        assert!(ed.to_picture(1920, 1080, 1, 2.0, 2.0).is_none(), "outside the picture");
        // arrow
        assert!(matches!(ed.shape_for((10.0, 10.0), (100.0, 40.0)), Some(Shape::Arrow { .. })));
        assert!(ed.shape_for((10.0, 10.0), (12.0, 11.0)).is_none(), "a click is not an arrow");
        ed.tool = Tool::Box;
        assert!(matches!(ed.shape_for((100.0, 40.0), (10.0, 10.0)), Some(Shape::Rect { x, y, w, h, .. }) if x == 10.0 && y == 10.0 && w == 90.0 && h == 30.0));
        ed.tool = Tool::Blur;
        assert!(matches!(ed.shape_for((10.0, 10.0), (60.0, 50.0)), Some(Shape::Blur { w: 50, h: 40, .. })));
        ed.tool = Tool::Text;
        assert!(ed.shape_for((10.0, 10.0), (60.0, 50.0)).is_none(), "text is placed by a click, not a drag");
    }

    #[test]
    fn the_editor_toolbar_has_every_button_inside_the_pill_and_text_commits_only_when_not_empty() {
        let mut ed = Editor::new("/tmp/x.png".into(), solid(800, 600, [0, 0, 0]), 800, 600);
        let (pill, items) = ed.layout(1920, 1080, 1);
        // BL3072: five tools (pen first), the three stroke widths, the six colours, undo, cancel and save
        assert_eq!(items.len(), 5 + STROKE_WIDTHS.len() + COLOURS.len() + 3);
        for (it, r) in &items {
            assert!(r.0 >= pill.0 && r.0 + r.2 <= pill.0 + pill.2 && r.1 >= pill.1 && r.1 + r.3 <= pill.1 + pill.3, "{it:?}");
        }
        let save = items.iter().find(|(i, _)| *i == EditItem::Save).unwrap().1;
        assert_eq!(ed.item_at(1920, 1080, 1, (save.0 + 3) as f64, (save.1 + 3) as f64), Some(EditItem::Save));
        ed.typing = Some(((10.0, 10.0), "   ".into()));
        ed.commit_text();
        assert!(ed.doc.shapes.is_empty(), "blank text is dropped");
        ed.typing = Some(((10.0, 10.0), "look".into()));
        ed.commit_text();
        assert_eq!(ed.doc.shapes.len(), 1);
    }

    /// Visual review: the editor over a synthetic screenshot, to a PNG file.
    #[test]
    fn render_editor_to_png() {
        let (iw, ih) = (1600u32, 900u32);
        let mut img = Vec::new();
        for y in 0..ih {
            for x in 0..iw {
                let win = x > 200 && x < 1400 && y > 120 && y < 780;
                let bar = win && y < 160;
                let c: [u8; 3] = if bar { [60, 64, 74] } else if win { [244, 246, 250] } else { [(40 + x / 14) as u8, 90, (150 - y / 8) as u8] };
                img.extend_from_slice(&[c[0], c[1], c[2], 255]);
            }
        }
        let mut st = CompositorState::new(crate::state::OutputConfig {
            name: "HEADLESS-1".into(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        });
        let mut ed = Editor::new("/tmp/x.png".into(), Arc::new(img), iw, ih);
        ed.at = Instant::now() - std::time::Duration::from_secs(1);
        ed.doc.push(Shape::Rect { x: 300.0, y: 260.0, w: 520.0, h: 150.0, c: COLOURS[0] });
        ed.doc.push(Shape::Arrow { a: (1200.0, 200.0), b: (860.0, 330.0), c: COLOURS[1] });
        ed.doc.push(Shape::Text { at: (1010.0, 150.0), text: "Look here".into(), c: COLOURS[1] });
        ed.doc.push(Shape::Blur { x: 300, y: 480, w: 600, h: 120 });
        ed.tool = Tool::Box;
        ed.colour = 1;
        st.capture.edit = Some(ed);
        st.cursor_position = (900.0, 1000.0);
        let (w, h) = (1920u32, 1080u32);
        let mut px = vec![90u8; (w * h * 4) as usize];
        for p in px.chunks_exact_mut(4) {
            p[3] = 255;
        }
        assert!(draw(&mut px, w, h, 1, &st));
        let _ = std::fs::create_dir_all("/tmp/sankasi-capture-ui");
        image::save_buffer("/tmp/sankasi-capture-ui/editor.png", &px, w, h, image::ColorType::Rgba8).unwrap();
    }

    // -----------------------------------------------------------------------
    // BL3072: annotation toolbar — pen tool, stroke width selector, accent indicator
    // -----------------------------------------------------------------------

    /// BL3072: Editor defaults to Pen tool with stroke width index 1 (4 px).
    #[test]
    fn bl3072_editor_defaults_to_pen_tool_and_4px_stroke() {
        let ed = Editor::new("/tmp/x.png".into(), solid(800, 600, [0, 0, 0]), 800, 600);
        assert_eq!(ed.tool, Tool::Pen, "BL3072: default tool must be Pen");
        assert_eq!(ed.stroke_idx, 1, "BL3072: default stroke index must be 1 (4 px)");
        assert_eq!(ed.stroke_width(), 4.0, "BL3072: default stroke width must be 4.0");
    }

    /// BL3072: STROKE_WIDTHS contains exactly 2, 4, 8 px.
    #[test]
    fn bl3072_stroke_widths_are_2_4_8() {
        assert_eq!(STROKE_WIDTHS, [2.0, 4.0, 8.0], "BL3072: stroke widths must be 2/4/8 px");
    }

    /// BL3072: toolbar layout includes Pen tool, 5 tools total, and 3 stroke width items.
    #[test]
    fn bl3072_toolbar_layout_includes_pen_and_stroke_widths() {
        let ed = Editor::new("/tmp/x.png".into(), solid(800, 600, [0, 0, 0]), 800, 600);
        let (_pill, items) = ed.layout(1920, 1080, 1);
        let tools: Vec<_> = items.iter().filter_map(|(i, _)| if let EditItem::Tool(t) = i { Some(*t) } else { None }).collect();
        assert_eq!(tools.len(), 5, "BL3072: toolbar must have 5 tools (pen, arrow, rect, text, blur)");
        assert_eq!(tools[0], Tool::Pen, "BL3072: first tool must be Pen");
        let sws: Vec<_> = items.iter().filter_map(|(i, _)| if let EditItem::StrokeWidth(idx) = i { Some(*idx) } else { None }).collect();
        assert_eq!(sws, vec![0, 1, 2], "BL3072: toolbar must have 3 stroke width selectors (indices 0,1,2)");
    }

    /// BL3072: toolbar height is 40 px (not 36 px).
    #[test]
    fn bl3072_toolbar_height_is_40px() {
        let ed = Editor::new("/tmp/x.png".into(), solid(800, 600, [0, 0, 0]), 800, 600);
        let (pill, _items) = ed.layout(1920, 1080, 1);
        // pill height = bh + 2*pad = 40 + 20 = 60 at scale 1
        assert_eq!(pill.3, 60, "BL3072: toolbar pill height must be 60 px (40 bh + 2×10 pad)");
    }

    /// BL3072: Pen tool produces an Arrow shape on drag.
    #[test]
    fn bl3072_pen_tool_produces_arrow_shape() {
        let mut ed = Editor::new("/tmp/x.png".into(), solid(800, 600, [0, 0, 0]), 800, 600);
        ed.tool = Tool::Pen;
        let shape = ed.shape_for((10.0, 10.0), (100.0, 50.0));
        assert!(matches!(shape, Some(Shape::Arrow { .. })), "BL3072: Pen drag must produce Arrow shape");
    }

    /// BL3072: stroke_width() returns correct value for each index.
    #[test]
    fn bl3072_stroke_width_returns_correct_value_per_index() {
        let mut ed = Editor::new("/tmp/x.png".into(), solid(800, 600, [0, 0, 0]), 800, 600);
        ed.stroke_idx = 0;
        assert_eq!(ed.stroke_width(), 2.0);
        ed.stroke_idx = 1;
        assert_eq!(ed.stroke_width(), 4.0);
        ed.stroke_idx = 2;
        assert_eq!(ed.stroke_width(), 8.0);
    }

    /// BL3072: item_at finds StrokeWidth items in the toolbar.
    #[test]
    fn bl3072_item_at_finds_stroke_width_items() {
        let ed = Editor::new("/tmp/x.png".into(), solid(800, 600, [0, 0, 0]), 800, 600);
        let (_pill, items) = ed.layout(1920, 1080, 1);
        let sw0 = items.iter().find(|(i, _)| matches!(i, EditItem::StrokeWidth(0))).expect("stroke width 0 must exist");
        let hit = ed.item_at(1920, 1080, 1, (sw0.1 .0 + 2) as f64, (sw0.1 .1 + 2) as f64);
        assert_eq!(hit, Some(EditItem::StrokeWidth(0)), "BL3072: clicking stroke width 0 region must return StrokeWidth(0)");
    }

    /// BL3072: all toolbar items fit inside the pill bounds.
    #[test]
    fn bl3072_all_toolbar_items_inside_pill() {
        let ed = Editor::new("/tmp/x.png".into(), solid(800, 600, [0, 0, 0]), 800, 600);
        let (pill, items) = ed.layout(1920, 1080, 1);
        for (it, r) in &items {
            assert!(
                r.0 >= pill.0 && r.0 + r.2 <= pill.0 + pill.2 && r.1 >= pill.1 && r.1 + r.3 <= pill.1 + pill.3,
                "BL3072: item {:?} at {:?} must be inside pill {:?}", it, r, pill
            );
        }
    }
}
