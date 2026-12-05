//! Desktop sheaf, gathered tablet (docs/design/desktop-sheaf.md section 3): the geometry and the paint.
//!
//! This module draws; it holds no sheaf state. The sheaf model (state machine, arc geometry) lives in the
//! desktop-actions crate and feeds this with a tile rectangle, the item count and the dominant tone.
//! Everything the spec leaves visual stays "design spec (pending)" and uses existing theme colours passed in by
//! the caller: the direction the backing edges peel (up, narrowing towards the back, after the section 3 diagram),
//! the count chip fill and the glyph artwork.

/// Tablet inset inside its tile, points (section 3 table).
pub const TABLET_INSET: f32 = 2.0;
/// Tablet corner radius, points.
pub const TABLET_CORNER: f32 = 12.0;
/// Most backing edges a tablet draws.
pub const MAX_BACKING_EDGES: usize = 3;
/// How far each backing edge sits from the one in front of it, points.
pub const BACKING_OFFSET: f32 = 3.0;
/// Alpha of backing edge 1 (nearest the face), 2 and 3, of the item dominant tone.
pub const BACKING_ALPHA: [f32; MAX_BACKING_EDGES] = [0.90, 0.80, 0.70];
/// Count chip side and corner radius, and its inset from the tablet bottom-right corner, points.
pub const CHIP_SIDE: f32 = 18.0;
pub const CHIP_CORNER: f32 = 6.0;
pub const CHIP_INSET: f32 = 2.0;

/// A rectangle in points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PtRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl PtRect {
    pub fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        PtRect { x, y, w, h }
    }
    pub fn right(&self) -> f32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }
    pub fn inset(&self, d: f32) -> PtRect {
        PtRect::new(self.x + d, self.y + d, self.w - 2.0 * d, self.h - 2.0 * d)
    }
}

/// Where everything of a gathered tablet sits, in points.
#[derive(Clone, Debug, PartialEq)]
pub struct TabletGeometry {
    /// The whole tablet, backing edges included: the tile inset by [`TABLET_INSET`].
    pub bounds: PtRect,
    /// The front plate that carries the representative item.
    pub face: PtRect,
    /// Backing edge 1 (nearest the face) first; edge `i` (1-based) sits `3 * i` points above the face top and is
    /// `3 * i` points narrower on each side.
    pub backing: Vec<PtRect>,
    /// The count chip.
    pub chip: PtRect,
}

/// How many backing edges `count` items earn: one per item behind the face, at most three.
pub fn backing_edge_count(count: usize) -> usize {
    count.saturating_sub(1).min(MAX_BACKING_EDGES)
}

impl TabletGeometry {
    pub fn new(tile: PtRect, count: usize) -> TabletGeometry {
        let bounds = tile.inset(TABLET_INSET);
        let n = backing_edge_count(count);
        let lift = BACKING_OFFSET * n as f32;
        let face = PtRect::new(bounds.x, bounds.y + lift, bounds.w, bounds.h - lift);
        let backing = (1..=n)
            .map(|i| {
                let d = BACKING_OFFSET * i as f32;
                PtRect::new(face.x + d, face.y - d, face.w - 2.0 * d, face.h + d)
            })
            .collect();
        let chip = PtRect::new(
            bounds.right() - CHIP_INSET - CHIP_SIDE,
            bounds.bottom() - CHIP_INSET - CHIP_SIDE,
            CHIP_SIDE,
            CHIP_SIDE,
        );
        TabletGeometry { bounds, face, backing, chip }
    }
}

/// A straight-alpha RGBA8 canvas, `scale` device pixels per point.
pub struct Canvas {
    pub px: Vec<u8>,
    pub w: u32,
    pub h: u32,
    pub scale: u32,
}

impl Canvas {
    pub fn transparent(w: u32, h: u32, scale: u32) -> Canvas {
        Canvas { px: vec![0; (w * h * 4) as usize], w, h, scale: scale.max(1) }
    }

    /// Draw one device pixel *behind* what is already there (destination-over), coverage folded into `a`.
    fn under(&mut self, x: i32, y: i32, rgb: [u8; 3], a: f32) {
        if x < 0 || y < 0 || x as u32 >= self.w || y as u32 >= self.h || a <= 0.0 {
            return;
        }
        let o = ((y as u32 * self.w + x as u32) * 4) as usize;
        let da = self.px[o + 3] as f32 / 255.0;
        // An edge shows only where no nearer plate is (more than half) there: edges do not stack their alphas.
        let a = if da > 0.5 { 0.0 } else { a };
        if a <= 0.0 {
            return;
        }
        let out = da + a * (1.0 - da);
        for c in 0..3 {
            let v = (self.px[o + c] as f32 * da + rgb[c] as f32 * a * (1.0 - da)) / out;
            self.px[o + c] = v.round().clamp(0.0, 255.0) as u8;
        }
        self.px[o + 3] = (out * 255.0).round().clamp(0.0, 255.0) as u8;
    }

    /// Source-over one device pixel with coverage already folded into `a` (0..=1).
    fn over(&mut self, x: i32, y: i32, rgb: [u8; 3], a: f32) {
        if x < 0 || y < 0 || x as u32 >= self.w || y as u32 >= self.h || a <= 0.0 {
            return;
        }
        let o = ((y as u32 * self.w + x as u32) * 4) as usize;
        let da = self.px[o + 3] as f32 / 255.0;
        let out = a + da * (1.0 - a);
        for c in 0..3 {
            let v = (rgb[c] as f32 * a + self.px[o + c] as f32 * da * (1.0 - a)) / out;
            self.px[o + c] = v.round().clamp(0.0, 255.0) as u8;
        }
        self.px[o + 3] = (out * 255.0).round().clamp(0.0, 255.0) as u8;
    }

    /// Fill the squircle `r` (points, corner radius `radius` points) with `rgb` at `alpha`, `colour_at` choosing
    /// the colour of each device pixel (so a face can carry a thumbnail under the same coverage).
    pub fn fill_squircle_with(&mut self, r: PtRect, radius: f32, alpha: f32, mut colour_at: impl FnMut(u32, u32) -> ([u8; 3], f32)) {
        let k = self.scale as f32;
        let (x0, y0, x1, y1) = (r.x * k, r.y * k, r.right() * k, r.bottom() * k);
        for y in y0.floor() as i32..y1.ceil() as i32 {
            for x in x0.floor() as i32..x1.ceil() as i32 {
                let cov = squircle_pixel_coverage(x as f32 - x0, y as f32 - y0, x1 - x0, y1 - y0, radius * k);
                if cov > 0.0 {
                    let (rgb, a) = colour_at((x as f32 - x0) as u32, (y as f32 - y0) as u32);
                    self.over(x, y, rgb, cov * alpha * a);
                }
            }
        }
    }

    pub fn fill_squircle(&mut self, r: PtRect, radius: f32, rgb: [u8; 3], alpha: f32) {
        self.fill_squircle_with(r, radius, alpha, |_, _| (rgb, 1.0));
    }

    /// Like [`Canvas::fill_squircle`], drawn behind what is already on the canvas.
    pub fn fill_squircle_behind(&mut self, r: PtRect, radius: f32, rgb: [u8; 3], alpha: f32) {
        let k = self.scale as f32;
        let (x0, y0, x1, y1) = (r.x * k, r.y * k, r.right() * k, r.bottom() * k);
        for y in y0.floor() as i32..y1.ceil() as i32 {
            for x in x0.floor() as i32..x1.ceil() as i32 {
                let cov = squircle_pixel_coverage(x as f32 - x0, y as f32 - y0, x1 - x0, y1 - y0, radius * k);
                self.under(x, y, rgb, cov * alpha);
            }
        }
    }

    pub fn alpha_at(&self, x: u32, y: u32) -> u8 {
        self.px[((y * self.w + x) * 4 + 3) as usize]
    }
}

impl Canvas {
    /// Composite `src` onto this canvas about the point `about` (device pixels, the same in both) scaled by `scale` and
    /// faded to `opacity`: the contracted tablet of section 5.3. Bilinear, source-over; both canvases have the same
    /// device scale.
    pub fn composite_scaled(&mut self, src: &Canvas, about: (f32, f32), scale: f32, opacity: f32) {
        if scale <= 0.0 || opacity <= 0.0 {
            return;
        }
        let (x0, y0) = ((about.0 - about.0 * scale - 1.0).floor().max(0.0) as i32, (about.1 - about.1 * scale - 1.0).floor().max(0.0) as i32);
        let (x1, y1) = (((about.0 + (src.w as f32 - about.0) * scale) + 2.0).ceil() as i32, ((about.1 + (src.h as f32 - about.1) * scale) + 2.0).ceil() as i32);
        for dy in y0..y1.min(self.h as i32) {
            for dx in x0..x1.min(self.w as i32) {
                // the source position this device pixel centre came from
                let sx = (dx as f32 + 0.5 - about.0) / scale + about.0 - 0.5;
                let sy = (dy as f32 + 0.5 - about.1) / scale + about.1 - 0.5;
                if sx < -0.5 || sy < -0.5 || sx > src.w as f32 - 0.5 || sy > src.h as f32 - 0.5 {
                    continue;
                }
                let (fx, fy) = (sx.floor(), sy.floor());
                let (tx, ty) = (sx - fx, sy - fy);
                let mut acc = [0.0f32; 4];
                for (ox, oy, w) in [(0, 0, (1.0 - tx) * (1.0 - ty)), (1, 0, tx * (1.0 - ty)), (0, 1, (1.0 - tx) * ty), (1, 1, tx * ty)] {
                    let (px, py) = ((fx as i32 + ox).clamp(0, src.w as i32 - 1) as u32, (fy as i32 + oy).clamp(0, src.h as i32 - 1) as u32);
                    let o = ((py * src.w + px) * 4) as usize;
                    let a = src.px[o + 3] as f32 / 255.0;
                    // premultiplied accumulation
                    for c in 0..3 {
                        acc[c] += src.px[o + c] as f32 * a * w;
                    }
                    acc[3] += a * w;
                }
                if acc[3] > 0.0 {
                    let rgb = [acc[0] / acc[3], acc[1] / acc[3], acc[2] / acc[3]];
                    self.over(dx, dy, [rgb[0].round() as u8, rgb[1].round() as u8, rgb[2].round() as u8], acc[3] * opacity);
                }
            }
        }
    }
}

/// Paint the tablet with the pose of the sheaf's motion (section 5.3): drawn at full size, then contracted about the tile
/// centre to `scale` and faded to `opacity`.
pub fn paint_tablet_posed(canvas: &mut Canvas, tile: PtRect, count: usize, paint: &TabletPaint, scale: f32, opacity: f32) -> TabletGeometry {
    let mut full = Canvas::transparent(canvas.w, canvas.h, canvas.scale);
    let g = paint_tablet(&mut full, tile, count, paint);
    let k = canvas.scale as f32;
    let about = ((tile.x + tile.w / 2.0) * k, (tile.y + tile.h / 2.0) * k);
    canvas.composite_scaled(&full, about, scale, opacity);
    g
}

/// Coverage of the device pixel whose top-left is (`px`, `py`) inside a `w` x `h` device-pixel squircle with corner
/// radius `r` (a superellipse of exponent 3.2, the continuous corner the window chrome uses).
pub fn squircle_pixel_coverage(px: f32, py: f32, w: f32, h: f32, r: f32) -> f32 {
    let (cx, cy) = (px + 0.5, py + 0.5);
    if cx < 0.0 || cy < 0.0 || cx > w || cy > h {
        return 0.0;
    }
    let r = r.min(w / 2.0).min(h / 2.0).max(0.0);
    let dx = (r - cx).max(cx - (w - r)).max(0.0) / r.max(1e-6);
    let dy = (r - cy).max(cy - (h - r)).max(0.0) / r.max(1e-6);
    if dx <= 0.0 || dy <= 0.0 {
        // straight edge: partial coverage on a fractional boundary
        let edge = (cx.min(w - cx)).min(cy.min(h - cy));
        return (edge + 0.5).clamp(0.0, 1.0);
    }
    let n = 3.2f32;
    let s = (dx.powf(n) + dy.powf(n)).powf(1.0 / n);
    ((1.0 - s) * r + 0.5).clamp(0.0, 1.0)
}

/// What a tablet is drawn from.
pub struct TabletPaint {
    /// The item dominant tone the backing edges take their colour from.
    pub dominant: [u8; 3],
    /// Face fill (the representative thumbnail stands in here until BL1557 wires it): an opaque colour.
    pub face_fill: [u8; 3],
    /// Chip fill (a monochrome template, so one colour).
    pub chip_fill: [u8; 3],
}

/// Paint the gathered tablet of `count` items in `tile` (points) onto `canvas`.
pub fn paint_tablet(canvas: &mut Canvas, tile: PtRect, count: usize, paint: &TabletPaint) -> TabletGeometry {
    let g = TabletGeometry::new(tile, count);
    // Nearest first, each further edge drawn behind what is there, so an edge shows only where nothing nearer covers it
    // and its alpha is the spec alpha rather than a stack of them.
    canvas.fill_squircle(g.face, TABLET_CORNER, paint.face_fill, 1.0);
    for (i, r) in g.backing.iter().enumerate() {
        canvas.fill_squircle_behind(*r, TABLET_CORNER, paint.dominant, BACKING_ALPHA[i]);
    }
    canvas.fill_squircle(g.chip, CHIP_CORNER, paint.chip_fill, 1.0);
    g
}

// ---- BL1556: the face is one coverage mask with the fill applied under it (section 3.1) ----

/// The three appearances a sheaf face is drawn in. They share one mask; only the fill differs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Appearance {
    Light,
    Dark,
    Tinted,
}

/// An opaque RGB thumbnail (`w` x `h` device pixels, tightly packed RGB).
#[derive(Clone, Debug, PartialEq)]
pub struct Thumb {
    pub w: u32,
    pub h: u32,
    pub rgb: Vec<u8>,
}

impl Thumb {
    fn sample(&self, x: u32, y: u32, fw: u32, fh: u32) -> [u8; 3] {
        let tx = (x * self.w / fw.max(1)).min(self.w - 1);
        let ty = (y * self.h / fh.max(1)).min(self.h - 1);
        let o = ((ty * self.w + tx) * 3) as usize;
        [self.rgb[o], self.rgb[o + 1], self.rgb[o + 2]]
    }
}

/// What lies under the face mask.
#[derive(Clone, Debug, PartialEq)]
pub enum FaceFill {
    /// One flat colour: the appearance foreground.
    Tone([u8; 3]),
    /// The representative item thumbnail.
    Thumbnail(Thumb),
}

/// The fill for `appearance`. Tinted takes the appearance foreground and never the item colours (section 10.3);
/// Light and Dark show the thumbnail, or the foreground when there is none.
pub fn face_fill_for(appearance: Appearance, fg: [u8; 3], thumb: Option<&Thumb>) -> FaceFill {
    match (appearance, thumb) {
        (Appearance::Tinted, _) | (_, None) => FaceFill::Tone(fg),
        (_, Some(t)) => FaceFill::Thumbnail(t.clone()),
    }
}

/// The single-channel coverage mask of the face: `w` x `h` device pixels of squircle coverage, one byte each. The same
/// bytes for every appearance.
pub fn face_mask(face: PtRect, scale: u32) -> (u32, u32, Vec<u8>) {
    let k = scale.max(1) as f32;
    let (w, h) = ((face.w * k).round() as u32, (face.h * k).round() as u32);
    let mut m = Vec::with_capacity((w * h) as usize);
    for y in 0..h {
        for x in 0..w {
            let c = squircle_pixel_coverage(x as f32, y as f32, w as f32, h as f32, TABLET_CORNER * k);
            m.push((c * 255.0).round() as u8);
        }
    }
    (w, h, m)
}

/// Paint the face: the fill, under the one coverage mask.
pub fn paint_face(canvas: &mut Canvas, face: PtRect, fill: &FaceFill) {
    let (fw, fh, mask) = face_mask(face, canvas.scale);
    let k = canvas.scale as f32;
    let (x0, y0) = ((face.x * k).round() as i32, (face.y * k).round() as i32);
    for y in 0..fh {
        for x in 0..fw {
            let cov = mask[(y * fw + x) as usize] as f32 / 255.0;
            let rgb = match fill {
                FaceFill::Tone(c) => *c,
                FaceFill::Thumbnail(t) => t.sample(x, y, fw, fh),
            };
            canvas.over(x0 + x as i32, y0 + y as i32, rgb, cov);
        }
    }
}

// ---- BL1557: the representative item and the tablet states (sections 3.2 and 3.3) ----

/// The face item: the first by the desktop sort order `cmp`, so the tablet never disagrees with the fan.
pub fn representative<T>(items: &[T], cmp: impl FnMut(&&T, &&T) -> std::cmp::Ordering) -> Option<&T> {
    items.iter().min_by(cmp)
}

/// What a tablet can carry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TabletState {
    Normal { count: usize },
    Empty,
    /// The folder is on an unreachable provider: the last known thumbnail, desaturated.
    Stale { count: usize },
    /// Permission refused.
    Unreadable,
}

/// Saturation removed from a stale face.
pub const STALE_DESATURATION: f32 = 0.40;
/// The stale mark after the count (the mark artwork is design spec (pending); a text asterisk stands in).
pub const STALE_MARK: &str = "*";

impl TabletState {
    /// The chip text: the count, `0`, the count with the stale mark, or `!`.
    pub fn chip_label(&self) -> String {
        match self {
            TabletState::Normal { count } => count.to_string(),
            TabletState::Empty => "0".into(),
            TabletState::Stale { count } => format!("{count}{STALE_MARK}"),
            TabletState::Unreadable => "!".into(),
        }
    }
    /// How many items the backing edges are drawn for.
    pub fn count(&self) -> usize {
        match self {
            TabletState::Normal { count } | TabletState::Stale { count } => *count,
            TabletState::Empty | TabletState::Unreadable => 0,
        }
    }
}

/// Reduce the HSV saturation of `rgb` by `amount` (0.40 = to 60% of it), keeping value and hue.
pub fn desaturate(rgb: [u8; 3], amount: f32) -> [u8; 3] {
    let max = rgb.iter().copied().max().unwrap() as f32;
    let keep = 1.0 - amount;
    let f = |c: u8| (max - keep * (max - c as f32)).round().clamp(0.0, 255.0) as u8;
    [f(rgb[0]), f(rgb[1]), f(rgb[2])]
}

/// HSV saturation of `rgb`, 0..=1.
pub fn saturation(rgb: [u8; 3]) -> f32 {
    let max = rgb.iter().copied().max().unwrap() as f32;
    let min = rgb.iter().copied().min().unwrap() as f32;
    if max == 0.0 { 0.0 } else { (max - min) / max }
}

fn desaturated_thumb(t: &Thumb, amount: f32) -> Thumb {
    let rgb = t.rgb.chunks_exact(3).flat_map(|p| desaturate([p[0], p[1], p[2]], amount)).collect();
    Thumb { w: t.w, h: t.h, rgb }
}

/// Everything the state painter needs besides geometry.
pub struct StatePaint<'a> {
    pub appearance: Appearance,
    /// The appearance foreground: the tint, the empty/blocked glyph colour, and the face when there is no thumbnail.
    pub fg: [u8; 3],
    /// The face plate colour behind a glyph.
    pub plate: [u8; 3],
    pub dominant: [u8; 3],
    pub chip_fill: [u8; 3],
    pub chip_text: [u8; 3],
    pub thumb: Option<&'a Thumb>,
}

/// Paint a tablet in `state`: face (thumbnail / desaturated thumbnail / glyph), backing edges, and chip with its label.
pub fn paint_tablet_state(canvas: &mut Canvas, tile: PtRect, state: TabletState, p: &StatePaint) -> TabletGeometry {
    let g = TabletGeometry::new(tile, state.count());
    match state {
        TabletState::Normal { .. } => paint_face(canvas, g.face, &face_fill_for(p.appearance, p.fg, p.thumb)),
        TabletState::Stale { .. } => {
            let dim = p.thumb.map(|t| desaturated_thumb(t, STALE_DESATURATION));
            paint_face(canvas, g.face, &face_fill_for(p.appearance, p.fg, dim.as_ref()));
        }
        TabletState::Empty | TabletState::Unreadable => {
            paint_face(canvas, g.face, &FaceFill::Tone(p.plate));
            paint_glyph(canvas, g.face, state, p.fg);
        }
    }
    for (i, r) in g.backing.iter().enumerate() {
        canvas.fill_squircle_behind(*r, TABLET_CORNER, p.dominant, BACKING_ALPHA[i]);
    }
    canvas.fill_squircle(g.chip, CHIP_CORNER, p.chip_fill, 1.0);
    let k = canvas.scale as f32;
    let size = 11.0 * k;
    let label = state.chip_label();
    let font = super::inter_font_weight(600.0);
    let tw = {
        use ab_glyph::{Font, ScaleFont};
        let sc = font.as_scaled(size);
        label.chars().map(|c| sc.h_advance(sc.glyph_id(c))).sum::<f32>()
    };
    let tx = (g.chip.x * k + (g.chip.w * k - tw) / 2.0).max(0.0) as u32;
    let ty = (g.chip.y * k + (g.chip.h * k - size) / 2.0).max(0.0) as u32;
    let (w, h) = (canvas.w, canvas.h);
    super::draw_aa_text(&mut canvas.px, w, h, tx, ty, &label, [p.chip_text[0], p.chip_text[1], p.chip_text[2], 255], &font, size);
    g
}

/// The empty-state and blocked glyphs: a ring, with a diagonal bar for blocked. Artwork is design spec (pending);
/// these use the appearance foreground and the face geometry only.
fn paint_glyph(canvas: &mut Canvas, face: PtRect, state: TabletState, fg: [u8; 3]) {
    let k = canvas.scale as f32;
    let (cx, cy) = ((face.x + face.w / 2.0) * k, (face.y + face.h / 2.0) * k);
    let r = face.w.min(face.h) * 0.22 * k;
    let ring = 2.0 * k;
    let blocked = state == TabletState::Unreadable;
    for y in (cy - r - 2.0).floor() as i32..(cy + r + 2.0).ceil() as i32 {
        for x in (cx - r - 2.0).floor() as i32..(cx + r + 2.0).ceil() as i32 {
            let (dx, dy) = (x as f32 + 0.5 - cx, y as f32 + 0.5 - cy);
            let d = (dx * dx + dy * dy).sqrt();
            let mut a = (1.0 - (d - r).abs() / ring * 2.0 + 0.5).clamp(0.0, 1.0);
            if blocked && (dx + dy).abs() < ring * 0.7 && d < r {
                a = a.max(1.0);
            }
            canvas.over(x, y, fg, a);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TILE: PtRect = PtRect { x: 10.0, y: 6.0, w: 96.0, h: 96.0 };
    const DOMINANT: [u8; 3] = [200, 60, 40];

    fn render(scale: u32, count: usize) -> (Canvas, TabletGeometry) {
        let mut c = Canvas::transparent(120 * scale, 112 * scale, scale);
        let p = TabletPaint { dominant: DOMINANT, face_fill: [250, 250, 250], chip_fill: [20, 20, 20] };
        let g = paint_tablet(&mut c, TILE, count, &p);
        (c, g)
    }

    /// The bounding box (device px, exclusive max) of every pixel with alpha > 0.
    fn ink_bounds(c: &Canvas) -> (u32, u32, u32, u32) {
        let (mut x0, mut y0, mut x1, mut y1) = (u32::MAX, u32::MAX, 0, 0);
        for y in 0..c.h {
            for x in 0..c.w {
                if c.alpha_at(x, y) > 0 {
                    x0 = x0.min(x);
                    y0 = y0.min(y);
                    x1 = x1.max(x + 1);
                    y1 = y1.max(y + 1);
                }
            }
        }
        (x0, y0, x1, y1)
    }

    #[test]
    fn bl1555_tablet_bounds_are_the_tile_inset_by_2pt_at_1x_and_2x() {
        for scale in [1u32, 2] {
            let (c, g) = render(scale, 12);
            assert_eq!(g.bounds, PtRect::new(12.0, 8.0, 92.0, 92.0), "{scale}x geometry");
            let k = scale as f32;
            let (x0, y0, x1, y1) = ink_bounds(&c);
            // the tablet is drawn flush to its bounds: first/last ink within one device pixel of the rectangle
            // (the squircle corner has no ink at the exact corner, but the straight edges reach the bounds)
            assert!((x0 as f32 - 12.0 * k).abs() <= 1.0, "{scale}x left {x0}");
            assert!((y0 as f32 - 8.0 * k).abs() <= 1.0, "{scale}x top {y0}");
            assert!((x1 as f32 - 104.0 * k).abs() <= 1.0, "{scale}x right {x1}");
            assert!((y1 as f32 - 100.0 * k).abs() <= 1.0, "{scale}x bottom {y1}");
        }
    }

    #[test]
    fn bl1555_backing_edge_i_sits_3pt_times_i_away_with_alpha_090_080_070() {
        for scale in [1u32, 2] {
            let (c, g) = render(scale, 12);
            assert_eq!(g.backing.len(), 3);
            let k = scale as f32;
            let cx = ((g.face.x + g.face.w / 2.0) * k) as u32;
            for (i, want) in [0.90f32, 0.80, 0.70].into_iter().enumerate() {
                let n = i as f32 + 1.0;
                // edge i sticks out 3pt * i above the face; its own visible strip is the 3pt just above edge i-1
                assert_eq!(g.face.y - g.backing[i].y, 3.0 * n, "edge {n} offset");
                let strip_mid = (g.backing[i].y + 1.5) * k;
                let a = c.alpha_at(cx, strip_mid as u32) as f32;
                assert!((a - want * 255.0).abs() <= 1.0, "{scale}x edge {n}: alpha {a}, want {}", want * 255.0);
                // and it is the dominant tone
                let o = ((strip_mid as u32 * c.w + cx) * 4) as usize;
                assert_eq!(&c.px[o..o + 3], &DOMINANT, "{scale}x edge {n} colour");
            }
        }
    }

    #[test]
    fn bl1555_fewer_items_earn_fewer_backing_edges() {
        assert_eq!(backing_edge_count(0), 0);
        assert_eq!(backing_edge_count(1), 0);
        assert_eq!(backing_edge_count(2), 1);
        assert_eq!(backing_edge_count(3), 2);
        assert_eq!(backing_edge_count(4), 3);
        assert_eq!(backing_edge_count(500), 3);
        let g = TabletGeometry::new(TILE, 1);
        assert!(g.backing.is_empty());
        assert_eq!(g.face, g.bounds, "no backing edges: the face is the whole tablet");
    }

    #[test]
    fn bl1555_chip_is_18x18_at_the_bottom_right_2pt_inset() {
        for scale in [1u32, 2] {
            let (c, g) = render(scale, 12);
            assert_eq!((g.chip.w, g.chip.h), (18.0, 18.0));
            assert_eq!(g.bounds.right() - g.chip.right(), 2.0);
            assert_eq!(g.bounds.bottom() - g.chip.bottom(), 2.0);
            let k = scale as f32;
            // chip colour is dark; measure the dark pixels of the render
            let (mut x0, mut y0, mut x1, mut y1) = (u32::MAX, u32::MAX, 0, 0);
            for y in 0..c.h {
                for x in 0..c.w {
                    let o = ((y * c.w + x) * 4) as usize;
                    if c.px[o + 3] > 200 && c.px[o] < 60 {
                        x0 = x0.min(x);
                        y0 = y0.min(y);
                        x1 = x1.max(x + 1);
                        y1 = y1.max(y + 1);
                    }
                }
            }
            assert_eq!(((x1 - x0) as f32 / k, (y1 - y0) as f32 / k), (18.0, 18.0), "{scale}x chip ink size");
            assert!((x0 as f32 - g.chip.x * k).abs() <= 1.0 && (y0 as f32 - g.chip.y * k).abs() <= 1.0, "{scale}x chip origin");
        }
    }

    // ---- BL1556 ----

    fn gradient_thumb() -> Thumb {
        let (w, h) = (24u32, 24u32);
        let mut rgb = vec![];
        for y in 0..h {
            for x in 0..w {
                rgb.extend([(x * 10) as u8, (y * 10) as u8, 90]);
            }
        }
        Thumb { w, h, rgb }
    }

    fn face_render(scale: u32, appearance: Appearance, fg: [u8; 3]) -> Canvas {
        let mut c = Canvas::transparent(120 * scale, 112 * scale, scale);
        let g = TabletGeometry::new(TILE, 12);
        let t = gradient_thumb();
        paint_face(&mut c, g.face, &face_fill_for(appearance, fg, Some(&t)));
        c
    }

    #[test]
    fn bl1556_face_coverage_is_byte_identical_across_light_dark_and_tinted() {
        for scale in [1u32, 2] {
            let light = face_render(scale, Appearance::Light, [20, 20, 20]);
            let dark = face_render(scale, Appearance::Dark, [240, 240, 240]);
            let tinted = face_render(scale, Appearance::Tinted, [30, 120, 220]);
            let alpha = |c: &Canvas| c.px.chunks_exact(4).map(|p| p[3]).collect::<Vec<u8>>();
            assert!(alpha(&light).iter().any(|&a| a == 255) && alpha(&light).iter().any(|&a| a > 0 && a < 255), "{scale}x: a real mask");
            assert_eq!(alpha(&light), alpha(&dark), "{scale}x light vs dark coverage");
            assert_eq!(alpha(&light), alpha(&tinted), "{scale}x light vs tinted coverage");
            // only the fill differs
            let mid = |c: &Canvas| {
                let o = (((56 * scale) * c.w + 60 * scale) * 4) as usize;
                [c.px[o], c.px[o + 1], c.px[o + 2]]
            };
            assert_ne!(mid(&light), mid(&tinted));
            assert_eq!(mid(&tinted), [30, 120, 220], "{scale}x tinted is the appearance foreground, not the item colours");
        }
    }

    #[test]
    fn bl1556_one_mask_function_serves_every_appearance() {
        let g = TabletGeometry::new(TILE, 12);
        let (w, h, m) = face_mask(g.face, 2);
        assert_eq!(m.len(), (w * h) as usize);
        assert_eq!(m[(h / 2 * w + w / 2) as usize], 255);
        assert!(m[0] < 20, "the squircle corner is cut");
    }

    // ---- BL1557 ----

    #[derive(Debug)]
    struct F {
        name: &'static str,
        mtime: u64,
    }

    #[test]
    fn bl1557_representative_item_follows_the_sort_key() {
        let files = [
            F { name: "delta.txt", mtime: 300 },
            F { name: "alpha.txt", mtime: 500 },
            F { name: "echo.txt", mtime: 100 },
            F { name: "bravo.txt", mtime: 400 },
            F { name: "charlie.txt", mtime: 200 },
        ];
        let by_name = representative(&files, |a, b| a.name.cmp(b.name)).unwrap();
        let by_date_oldest = representative(&files, |a, b| a.mtime.cmp(&b.mtime)).unwrap();
        let by_date_newest = representative(&files, |a, b| b.mtime.cmp(&a.mtime)).unwrap();
        assert_eq!(by_name.name, "alpha.txt");
        assert_eq!(by_date_oldest.name, "echo.txt");
        assert_eq!(by_date_newest.name, "alpha.txt");
        assert_ne!(by_name.name, by_date_oldest.name, "changing the sort changes the face");
        assert!(representative::<F>(&[], |a, b| a.name.cmp(b.name)).is_none());
    }

    fn state_render(scale: u32, state: TabletState, thumb: Option<&Thumb>) -> (Canvas, TabletGeometry) {
        let mut c = Canvas::transparent(120 * scale, 112 * scale, scale);
        let p = StatePaint {
            appearance: Appearance::Light,
            fg: [30, 30, 30],
            plate: [235, 235, 235],
            dominant: DOMINANT,
            chip_fill: [20, 20, 20],
            chip_text: [255, 255, 255],
            thumb,
        };
        let g = paint_tablet_state(&mut c, TILE, state, &p);
        (c, g)
    }

    fn face_sample(c: &Canvas, g: &TabletGeometry) -> [u8; 3] {
        let k = c.scale as f32;
        let (x, y) = (((g.face.x + g.face.w * 0.3) * k) as u32, ((g.face.y + g.face.h * 0.3) * k) as u32);
        let o = ((y * c.w + x) * 4) as usize;
        [c.px[o], c.px[o + 1], c.px[o + 2]]
    }

    #[test]
    fn bl1557_stale_face_has_saturation_reduced_by_40_percent() {
        let t = Thumb { w: 4, h: 4, rgb: [200u8, 60, 40].repeat(16) };
        for scale in [1u32, 2] {
            let (n, gn) = state_render(scale, TabletState::Normal { count: 5 }, Some(&t));
            let (s, gs) = state_render(scale, TabletState::Stale { count: 5 }, Some(&t));
            let (sn, ss) = (saturation(face_sample(&n, &gn)), saturation(face_sample(&s, &gs)));
            assert!(sn > 0.5, "{scale}x normal face is saturated ({sn})");
            assert!((ss / sn - 0.60).abs() <= 0.01, "{scale}x stale saturation ratio {} (want 0.60 +/- 0.01)", ss / sn);
        }
    }

    #[test]
    fn bl1557_chip_labels_per_state() {
        assert_eq!(TabletState::Normal { count: 12 }.chip_label(), "12");
        assert_eq!(TabletState::Empty.chip_label(), "0");
        assert_eq!(TabletState::Stale { count: 12 }.chip_label(), "12*");
        assert_eq!(TabletState::Unreadable.chip_label(), "!");
    }

    #[test]
    fn bl1557_unreadable_chip_draws_the_bang_and_no_backing_edges() {
        for scale in [1u32, 2] {
            let (c, g) = state_render(scale, TabletState::Unreadable, None);
            assert!(g.backing.is_empty());
            let k = scale as f32;
            let (x0, y0) = ((g.chip.x * k) as u32, (g.chip.y * k) as u32);
            let mut light = 0;
            for y in y0..y0 + (18.0 * k) as u32 {
                for x in x0..x0 + (18.0 * k) as u32 {
                    let o = ((y * c.w + x) * 4) as usize;
                    if c.px[o] > 150 {
                        light += 1;
                    }
                }
            }
            assert!(light >= 3, "{scale}x the bang has ink ({light} light pixels)");
        }
    }

    #[test]
    fn bl1557_desaturate_keeps_value_and_scales_saturation() {
        let c = desaturate([200, 60, 40], 0.40);
        assert_eq!(*c.iter().max().unwrap(), 200);
        assert!((saturation(c) / saturation([200, 60, 40]) - 0.6).abs() < 0.01);
        assert_eq!(desaturate([90, 90, 90], 0.4), [90, 90, 90]);
    }

    #[test]
    fn bl1564_stack_positions_are_the_tablets_backing_edge_centres() {
        use sankasi_desktop_actions::sheaf::{arc::Point, motion::{stack_position, BACKING_OFFSET_PT}};
        assert_eq!(BACKING_OFFSET_PT, BACKING_OFFSET as f64, "one backing offset");
        let g = TabletGeometry::new(TILE, 12);
        let face = Point { x: (g.face.x + g.face.w / 2.0) as f64, y: (g.face.y + g.face.h / 2.0) as f64 };
        assert_eq!(g.backing.len(), 3);
        for (k, r) in g.backing.iter().enumerate() {
            let edge_centre = Point { x: (r.x + r.w / 2.0) as f64, y: (r.y + r.h / 2.0) as f64 };
            let p = stack_position(face, k + 1);
            assert!((p.x - edge_centre.x).abs() < 1e-4 && (p.y - edge_centre.y).abs() < 1e-4, "edge {}: {p:?} vs {edge_centre:?}", k + 1);
        }
        assert_eq!(stack_position(face, 0), face);
    }

    #[test]
    fn bl1565_unfurled_tablet_is_drawn_at_055_scale_and_030_opacity_and_a_click_gathers() {
        use sankasi_desktop_actions::sheaf::{arc::{Point, Rect}, hit::SheafHit, state::Intent};
        let paint = TabletPaint { dominant: DOMINANT, face_fill: [250, 250, 250], chip_fill: [20, 20, 20] };
        // gathered: scale 1, opacity 1
        let mut full = Canvas::transparent(120, 112, 1);
        paint_tablet_posed(&mut full, TILE, 12, &paint, 1.0, 1.0);
        let (gx0, gy0, gx1, gy1) = ink_bounds(&full);
        // unfurled pose from the sheaf's own model
        let mut s = SheafHit::new(Rect::new(10.0, 6.0, 96.0, 96.0), Rect::new(0.0, 0.0, 1920.0, 1080.0), 96.0, 5);
        s.toggle();
        let d = s.machine().transition_ms(Intent::Unfurl);
        s.tick(d);
        let r = s.tablet_rect();
        let scale = (r.w / 96.0) as f32;
        assert!((scale - 0.55).abs() < 1e-6, "{scale}");
        let (_, opacity) = sankasi_motion::sheaf::tablet_pose(1.0);
        let mut small = Canvas::transparent(120, 112, 1);
        paint_tablet_posed(&mut small, TILE, 12, &paint, scale, opacity as f32);
        let (sx0, sy0, sx1, sy1) = ink_bounds(&small);
        let (gw, gh) = ((gx1 - gx0) as f32, (gy1 - gy0) as f32);
        let (sw, sh) = ((sx1 - sx0) as f32, (sy1 - sy0) as f32);
        assert!((sw / gw - 0.55).abs() < 0.03 && (sh / gh - 0.55).abs() < 0.03, "drawn at {}x{} of {gw}x{gh}", sw, sh);
        // opacity: the most opaque pixel of the unfurled tablet is 30 percent
        let max_a = (0..small.h).flat_map(|y| (0..small.w).map(move |x| (x, y))).map(|(x, y)| small.alpha_at(x, y)).max().unwrap();
        assert!((max_a as f32 - 0.30 * 255.0).abs() <= 3.0, "max alpha {max_a}");
        // the contracted tablet is centred where the tile is
        let (cx, cy) = (((sx0 + sx1) as f32 / 2.0), ((sy0 + sy1) as f32 / 2.0));
        let (gcx, gcy) = (((gx0 + gx1) as f32 / 2.0), ((gy0 + gy1) as f32 / 2.0));
        assert!((cx - gcx).abs() <= 6.0 && (cy - gcy).abs() <= 6.0 + 0.0);
        // a click on it issues gather; the same point when gathered issues unfurl
        let centre = Point { x: 10.0 + 48.0, y: 6.0 + 48.0 };
        assert_eq!(s.click(centre), Some(Intent::Gather));
        let d = s.machine().transition_ms(Intent::Gather);
        s.tick(d);
        assert_eq!(s.click(centre), Some(Intent::Unfurl));
    }

    // ---- BL2098: real tablet appearance tint (desktop-sheaf.md §3.1, §10.3) ----

    /// Render a full tablet state and return the canvas for pixel inspection.
    fn tablet_render(appearance: Appearance, fg: [u8; 3], thumb: Option<&Thumb>) -> (Canvas, TabletGeometry) {
        let mut c = Canvas::transparent(120 * 2, 112 * 2, 2);
        let p = StatePaint {
            appearance,
            fg,
            plate: [235, 235, 235],
            dominant: DOMINANT,
            chip_fill: fg,
            chip_text: if appearance == Appearance::Light { [255, 255, 255] } else { [20, 20, 20] },
            thumb,
        };
        let g = paint_tablet_state(&mut c, TILE, TabletState::Normal { count: 7 }, &p);
        (c, g)
    }

    /// Sample the RGB of a pixel inside the face region (30% offset from top-left).
    fn face_rgb(c: &Canvas, g: &TabletGeometry) -> [u8; 3] {
        let k = c.scale as f32;
        let (x, y) = (((g.face.x + g.face.w * 0.3) * k) as u32, ((g.face.y + g.face.h * 0.3) * k) as u32);
        let o = ((y * c.w + x) * 4) as usize;
        [c.px[o], c.px[o + 1], c.px[o + 2]]
    }

    /// Sample the RGB of a pixel inside the chip region (centre of chip rect).
    fn chip_rgb(c: &Canvas, g: &TabletGeometry) -> [u8; 3] {
        let k = c.scale as f32;
        let (x, y) = (((g.chip.x + g.chip.w * 0.25) * k) as u32, ((g.chip.y + g.chip.h * 0.25) * k) as u32);
        let o = ((y * c.w + x) * 4) as usize;
        [c.px[o], c.px[o + 1], c.px[o + 2]]
    }

    /// BL2098: the face mask coverage is byte-identical across light, dark and tinted
    /// appearances — one mask serves all three (§3.1).
    #[test]
    fn bl2098_face_mask_is_identical_across_all_three_appearances() {
        let fg_light = [20, 20, 20];
        let fg_dark = [240, 240, 240];
        let fg_tinted = [30, 120, 220];
        let t = gradient_thumb();

        let (light, _) = tablet_render(Appearance::Light, fg_light, Some(&t));
        let (dark, _) = tablet_render(Appearance::Dark, fg_dark, Some(&t));
        let (tinted, _) = tablet_render(Appearance::Tinted, fg_tinted, Some(&t));

        let alpha = |c: &Canvas| c.px.chunks_exact(4).map(|p| p[3]).collect::<Vec<u8>>();
        assert_eq!(alpha(&light), alpha(&dark), "BL2098: light vs dark mask must be identical");
        assert_eq!(alpha(&light), alpha(&tinted), "BL2098: light vs tinted mask must be identical");
    }

    /// BL2098: in tinted mode the face pixels equal the appearance foreground,
    /// never the item's thumbnail colours (§10.3).
    #[test]
    fn bl2098_tinted_face_uses_foreground_not_item_colours() {
        let fg = [30, 120, 220];
        // A bright red thumbnail that would be visually distinct from the blue foreground.
        let red_thumb = Thumb { w: 24, h: 24, rgb: vec![220u8, 40, 40].into_iter().cycle().take(24 * 24 * 3).collect() };

        let (tinted, g) = tablet_render(Appearance::Tinted, fg, Some(&red_thumb));
        let face = face_rgb(&tinted, &g);
        assert_eq!(face, fg, "BL2098: tinted face must be foreground {:?}, not item colour {:?}", fg, face);

        // Light mode with the same thumbnail should show the thumbnail, not the foreground.
        let (light, gl) = tablet_render(Appearance::Light, [20, 20, 20], Some(&red_thumb));
        let light_face = face_rgb(&light, &gl);
        assert_ne!(light_face, [20, 20, 20], "BL2098: light face with thumbnail must not be flat foreground");
    }

    /// BL2098: changing the representative item's colours does not change the
    /// tinted-mode face pixels — the face is always the appearance foreground.
    #[test]
    fn bl2098_changing_representative_item_does_not_change_tinted_face() {
        let fg = [30, 120, 220];
        let thumb_a = Thumb { w: 24, h: 24, rgb: vec![200u8, 60, 40].into_iter().cycle().take(24 * 24 * 3).collect() };
        let thumb_b = Thumb { w: 24, h: 24, rgb: vec![40u8, 200, 60].into_iter().cycle().take(24 * 24 * 3).collect() };

        let (a, ga) = tablet_render(Appearance::Tinted, fg, Some(&thumb_a));
        let (b, gb) = tablet_render(Appearance::Tinted, fg, Some(&thumb_b));

        let face_a = face_rgb(&a, &ga);
        let face_b = face_rgb(&b, &gb);
        assert_eq!(face_a, face_b, "BL2098: tinted face must be identical regardless of representative item");
        assert_eq!(face_a, fg, "BL2098: both tinted faces must equal the foreground");
    }

    /// BL2098: the count chip is tinted from the appearance foreground in all
    /// three modes — it is a monochrome template that inverts with the appearance (§10.3).
    #[test]
    fn bl2098_chip_fill_matches_foreground_in_all_appearances() {
        for &(appearance, fg) in &[
            (Appearance::Light, [20, 20, 20]),
            (Appearance::Dark, [240, 240, 240]),
            (Appearance::Tinted, [30, 120, 220]),
        ] {
            let (c, g) = tablet_render(appearance, fg, None);
            let chip = chip_rgb(&c, &g);
            assert_eq!(chip, fg, "BL2098: {:?} chip fill {:?} must equal foreground {:?}", appearance, chip, fg);
        }
    }
}
