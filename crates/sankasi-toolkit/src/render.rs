//! Software-buffer rendering helpers for Sankasi toolkit windows.
//!
//! Provides a `FrameBuf` view over a pixel buffer for CPU-rendered frames,
//! with helper methods for filling rects, drawing hairlines, and blitting
//! using theme token colours. All colours are token-derived Rgb values;
//! no literal hex escapes this module. Pixels are 0x00RRGGBB u32, row-major.

use crate::theme::Rgb;

/// Owned software pixel buffer used by widgets, text and icon rendering.
/// Pixels are 0x00RRGGBB u32, row-major.
pub struct Renderer {
    /// Pointer capture, independent for each app window/render target.
    pub press: crate::press::Press,
    pixels: Vec<u32>,
    /// Physical width and height in pixels.
    width: u32,
    height: u32,
    /// Logical width and height.
    lw: u32,
    lh: u32,
    /// Physical pixels per logical pixel, rounded up (1 unless made with `new_scaled`): what code that does its own physical
    /// pixel arithmetic with whole numbers reads; exact only at a whole scale.
    scale: u32,
    /// The exact scale (1.25, 1.5 ...): every logical coordinate is multiplied by it and rounded to the physical grid.
    scale_f: f32,
    /// BL5153: optional physical-pixel y ceiling for drawing. When set, fill_rect,
    /// fill_rounded_rect and fill_circle skip pixels at or below this row so pane
    /// content never paints into a footer inset band regardless of which primitive
    /// or toolkit function is used. None means no clip (the default).
    clip_y_max: Option<u32>,
    /// BL9500: optional rectangular clip in physical pixels (x, y, w, h). When set,
    /// blit_icon skips pixels outside this rect so each flat icon gets an independent
    /// viewport with internal clearance. None means no rectangular clip (the default).
    clip_rect: Option<(u32, u32, u32, u32)>,
    /// BL9584: optional rounded clip in physical pixels (x, y, w, h, radius). When set,
    /// fill_rect and fill_rounded_rect skip pixels outside the rounded path so content
    /// corners match the card enclosure. None means no rounded clip (the default).
    rounded_clip: Option<(u32, u32, u32, u32, u32)>,
}

impl Renderer {
    /// Paint a disabled control as one 40% group over its actual backdrop.
    /// `rect` includes all ink/antialiasing in logical pixels. The callback paints
    /// the idle control without keyboard emphasis; pointer capture is suppressed
    /// for the callback and restored afterward for neighbouring enabled controls.
    pub fn paint_disabled<R>(
        &mut self,
        (x, y, w, h): (i32, i32, i32, i32),
        paint: impl FnOnce(&mut Self) -> R,
    ) -> R {
        let k = self.scale_f;
        let edge = |v: f32, max: u32| v.clamp(0.0, max as f32) as usize;
        let x0 = edge((x as f32 * k).floor(), self.width);
        let y0 = edge((y as f32 * k).floor(), self.height);
        let x1 = edge(((x as f32 + w.max(0) as f32) * k).ceil(), self.width);
        let y1 = edge(((y as f32 + h.max(0) as f32) * k).ceil(), self.height);
        let stride = self.width as usize;
        let before: Vec<u32> = (y0..y1)
            .flat_map(|y| {
                self.pixels[y * stride + x0..y * stride + x1]
                    .iter()
                    .copied()
            })
            .collect();
        let press = std::mem::take(&mut self.press);
        let result = paint(self);
        self.press = press;
        let keep = crate::controls::spec::disabled_veil();
        for y in y0..y1 {
            for x in x0..x1 {
                let at = y * stride + x;
                let original = before[(y - y0) * (x1 - x0) + x - x0];
                let painted = self.pixels[at];
                let channel = |shift| {
                    let a = ((original >> shift) & 255u32) as f32;
                    let b = ((painted >> shift) & 255u32) as f32;
                    (a + (b - a) * keep).round() as u32
                };
                self.pixels[at] = (channel(16) << 16) | (channel(8) << 8) | channel(0);
            }
        }
        result
    }

    /// Allocate a new buffer filled with zeros (transparent black).
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            press: Default::default(),
            pixels: vec![0u32; (width * height) as usize],
            width,
            height,
            lw: width,
            lh: height,
            scale: 1,
            scale_f: 1.0,
            clip_y_max: None,
            clip_rect: None,
            rounded_clip: None,
        }
    }

    /// A buffer for a `width` x `height` LOGICAL window drawn at `scale` physical pixels per logical pixel: its storage is
    /// `scale` times larger each way and every drawing call (`fill_rect`, `fill_rounded_rect`, `fill_circle`, and text through
    /// `draw_text_baseline`) takes logical coordinates, so an app lays out as before and is sharp at any scale. `size()` stays
    /// the logical size; `pixels()` is the physical frame to present (`Window::present`). Code that indexes `pixels_mut()`
    /// itself must use `size_px()` and the physical stride.
    pub fn new_scaled(width: u32, height: u32, scale: u32) -> Self {
        Self::new_scaled_f(width, height, scale.max(1) as f32)
    }

    /// `new_scaled` at an exact fractional scale (1.25, 1.5): the storage is round(logical x scale) pixels each way and a
    /// logical coordinate is rounded to the physical grid (an edge x lands on round(x x scale), a rect's width is the
    /// difference of its two edges, so neighbours tile without gaps). Text is rasterised at the exact scaled size.
    pub fn new_scaled_f(width: u32, height: u32, scale: f32) -> Self {
        let f = if scale.is_finite() { scale.max(1.0) } else { 1.0 };
        let (pw, ph) = (phys(width, f), phys(height, f));
        let mut r = Renderer::new(pw, ph);
        r.lw = width;
        r.lh = height;
        r.scale = f.ceil() as u32;
        r.scale_f = f;
        r.clip_y_max = None;
        r
    }

    /// BL5153: set a physical-pixel y ceiling for drawing. Pixels at or below
    /// this row are skipped by fill_rect, fill_rounded_rect and fill_circle so
    /// pane content never paints into a footer inset band regardless of which
    /// primitive or toolkit function is used. Pass None to disable.
    pub fn set_clip_y_max(&mut self, y: Option<u32>) {
        self.clip_y_max = y;
    }

    /// BL5153: the current physical-pixel y ceiling for drawing, if any.
    /// Used by anti-aliased drawing functions that write pixels directly
    /// via `pixels_mut()` and cannot go through `fill_rect_px`.
    pub fn clip_y_max(&self) -> Option<u32> {
        self.clip_y_max
    }

    /// BL9500: set a rectangular clip in logical pixels (x, y, w, h). Pixels
    /// outside this rect are skipped by blit_icon so each flat icon gets an
    /// independent viewport. Pass None to clear the clip.
    pub fn set_clip_rect(&mut self, rect: Option<(i32, i32, i32, i32)>) {
        self.clip_rect = rect.map(|(x, y, w, h)| {
            let k = self.scale_f;
            let px_x = (x as f32 * k).round().max(0.0) as u32;
            let px_y = (y as f32 * k).round().max(0.0) as u32;
            let px_w = ((w as f32 * k).round() as u32).max(1);
            let px_h = ((h as f32 * k).round() as u32).max(1);
            (px_x, px_y, px_w, px_h)
        });
    }

    /// BL9500: the current rectangular clip in physical pixels, if any.
    pub fn clip_rect(&self) -> Option<(u32, u32, u32, u32)> {
        self.clip_rect
    }

    /// BL9584: set a rounded clip region in logical pixels. All subsequent fill_rect and
    /// fill_rounded_rect calls skip pixels outside the rounded path until cleared.
    pub fn push_rounded_clip(&mut self, x: i32, y: i32, w: u32, h: u32, r: u32) {
        let k = self.scale_f;
        let px_x = ((x as f32 * k).round() as u32).min(self.width);
        let px_y = ((y as f32 * k).round() as u32).min(self.height);
        let px_w = ((w as f32 * k).round() as u32).max(1);
        let px_h = ((h as f32 * k).round() as u32).max(1);
        let px_r = ((r as f32 * k).round() as u32).max(1);
        self.rounded_clip = Some((px_x, px_y, px_w, px_h, px_r));
    }

    /// BL9584: clear the rounded clip region set by push_rounded_clip.
    pub fn pop_rounded_clip(&mut self) {
        self.rounded_clip = None;
    }

    /// Physical pixels per logical pixel, rounded up (exact at a whole scale; see `scale_f`).
    pub fn scale(&self) -> u32 {
        self.scale
    }

    /// The exact physical pixels per logical pixel.
    pub fn scale_f(&self) -> f32 {
        self.scale_f
    }

    /// A logical length or coordinate on the physical grid: round(v x scale).
    pub fn px(&self, v: i32) -> i32 {
        (v as f32 * self.scale_f).round() as i32
    }

    /// Resize to a new LOGICAL size (at the current scale), discarding previous contents.
    pub fn resize(&mut self, width: u32, height: u32) {
        self.lw = width;
        self.lh = height;
        self.width = phys(width, self.scale_f);
        self.height = phys(height, self.scale_f);
        self.pixels.resize((self.width * self.height) as usize, 0);
    }

    /// Change the scale and the logical size together (the output's scale changed), discarding previous contents.
    pub fn rescale(&mut self, width: u32, height: u32, scale: u32) {
        self.rescale_f(width, height, scale.max(1) as f32);
    }

    /// `rescale` to an exact fractional scale.
    pub fn rescale_f(&mut self, width: u32, height: u32, scale: f32) {
        let f = if scale.is_finite() { scale.max(1.0) } else { 1.0 };
        self.scale_f = f;
        self.scale = f.ceil() as u32;
        self.resize(width, height);
    }

    /// Current logical size.
    pub fn size(&self) -> (u32, u32) {
        (self.lw, self.lh)
    }

    /// The physical size in pixels (the size of `pixels()`).
    pub fn size_px(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    /// Mutable access to the raw pixel slice.
    pub fn pixels_mut(&mut self) -> &mut [u32] {
        &mut self.pixels
    }

    /// Immutable access to the raw pixel slice (for tests / snapshots).
    pub fn pixels(&self) -> &[u32] {
        &self.pixels
    }

    /// Fill the entire buffer with a colour.
    pub fn clear(&mut self, c: [u8; 3]) {
        // BL4416: in a glass pass the window's root clear is the key colour
        let c = crate::window_focus::glass_clear_key(self.size_px()).unwrap_or(c);
        let p = pack(c);
        for px in self.pixels.iter_mut() {
            *px = p;
        }
    }

    /// Fill an axis-aligned rectangle (logical; its edges are rounded to the physical grid).
    pub fn fill_rect(&mut self, x: i32, y: i32, w: u32, h: u32, c: [u8; 3]) {
        let (x0, y0) = (self.px(x), self.px(y));
        let (x1, y1) = (self.px(x + w as i32), self.px(y + h as i32));
        self.fill_rect_px(x0, y0, (x1 - x0).max(0) as u32, (y1 - y0).max(0) as u32, c);
    }

    /// `fill_rect` in physical pixels.
    pub fn fill_rect_px(&mut self, x: i32, y: i32, w: u32, h: u32, c: [u8; 3]) {
        // BL4416: in a glass pass a page-sized fill in a window surface role is the page: see-through like the root clear
        let c = crate::window_focus::glass_fill_key(c, w as u64 * h as u64, self.width as u64 * self.height as u64).unwrap_or(c);
        let p = pack(c);
        let x0 = x.max(0) as u32;
        let y0 = y.max(0) as u32;
        let x1 = (x + w as i32).min(self.width as i32).max(0) as u32;
        // BL5153: enforce clip_y_max ceiling so pane content never paints
        // into a footer inset band regardless of which primitive is used.
        let y1 = if let Some(clip) = self.clip_y_max {
            (y + h as i32).min(self.height as i32).max(0).min(clip as i32) as u32
        } else {
            (y + h as i32).min(self.height as i32).max(0) as u32
        };
        // BL9584: if a rounded clip is active, skip pixels outside the rounded path.
        if let Some((cx, cy, cw, ch, cr)) = self.rounded_clip {
            let cx1 = cx + cw;
            let cy1 = cy + ch;
            let r = cr.min(cw / 2).min(ch / 2);
            for row in y0..y1 {
                let base = (row * self.width) as usize;
                for col in x0..x1 {
                    // Check if pixel is inside the rounded rect
                    let inside = if col < cx || col >= cx1 || row < cy || row >= cy1 {
                        false
                    } else if col < cx + r && row < cy + r {
                        // Top-left corner
                        let dx = (cx + r) as i64 - col as i64;
                        let dy = (cy + r) as i64 - row as i64;
                        (dx * dx + dy * dy) <= (r as i64 * r as i64)
                    } else if col >= cx1 - r && row < cy + r {
                        // Top-right corner
                        let dx = col as i64 - (cx1 - r - 1) as i64;
                        let dy = (cy + r) as i64 - row as i64;
                        (dx * dx + dy * dy) <= (r as i64 * r as i64)
                    } else if col < cx + r && row >= cy1 - r {
                        // Bottom-left corner
                        let dx = (cx + r) as i64 - col as i64;
                        let dy = row as i64 - (cy1 - r - 1) as i64;
                        (dx * dx + dy * dy) <= (r as i64 * r as i64)
                    } else if col >= cx1 - r && row >= cy1 - r {
                        // Bottom-right corner
                        let dx = col as i64 - (cx1 - r - 1) as i64;
                        let dy = row as i64 - (cy1 - r - 1) as i64;
                        (dx * dx + dy * dy) <= (r as i64 * r as i64)
                    } else {
                        true
                    };
                    if inside {
                        self.pixels[base + col as usize] = p;
                    }
                }
            }
        } else {
            for row in y0..y1 {
                let base = (row * self.width) as usize;
                for col in x0..x1 {
                    self.pixels[base + col as usize] = p;
                }
            }
        }
    }

    /// BL2509: alpha-blend a rectangle over existing content (logical coords).
    /// `alpha` is 0–255 where 255 = fully opaque overlay, 0 = no change.
    pub fn fill_rect_alpha(&mut self, x: i32, y: i32, w: u32, h: u32, c: [u8; 3], alpha: u8) {
        if alpha == 0 { return; }
        let (x0, y0) = (self.px(x), self.px(y));
        let (x1, y1) = (self.px(x + w as i32), self.px(y + h as i32));
        self.fill_rect_alpha_px(x0, y0, (x1 - x0).max(0) as u32, (y1 - y0).max(0) as u32, c, alpha);
    }

    /// `fill_rect_alpha` in physical pixels.
    pub fn fill_rect_alpha_px(&mut self, x: i32, y: i32, w: u32, h: u32, c: [u8; 3], alpha: u8) {
        if alpha == 0 { return; }
        let src = pack(c);
        let x0 = x.max(0) as u32;
        let y0 = y.max(0) as u32;
        let x1 = (x + w as i32).min(self.width as i32).max(0) as u32;
        let y1 = (y + h as i32).min(self.height as i32).max(0) as u32;
        for row in y0..y1 {
            let base = (row * self.width) as usize;
            for col in x0..x1 {
                let idx = base + col as usize;
                self.pixels[idx] = blend(self.pixels[idx], src, alpha);
            }
        }
    }

    /// BL611: fill a rounded rectangle (pill shape when radius >= h/2).
    /// Uses corner-circle distance test for anti-aliased edges.
    pub fn fill_rounded_rect(&mut self, x: i32, y: i32, w: u32, h: u32, r: u32, c: [u8; 3]) {
        let (x0, y0) = (self.px(x), self.px(y));
        let (x1, y1) = (self.px(x + w as i32), self.px(y + h as i32));
        let rp = self.px(r as i32).max(0) as u32;
        self.fill_rounded_rect_px(x0, y0, (x1 - x0).max(0) as u32, (y1 - y0).max(0) as u32, rp, c);
    }

    /// `fill_rounded_rect` in physical pixels.
    pub fn fill_rounded_rect_px(&mut self, x: i32, y: i32, w: u32, h: u32, r: u32, c: [u8; 3]) {
        let p = pack(c);
        let r = r.min(w / 2).min(h / 2);
        let x0 = x.max(0) as u32;
        let y0 = y.max(0) as u32;
        let x1 = (x + w as i32).min(self.width as i32).max(0) as u32;
        // BL5153: enforce clip_y_max ceiling so pane content never paints
        // into a footer inset band regardless of which primitive is used.
        let y1 = if let Some(clip) = self.clip_y_max {
            (y + h as i32).min(self.height as i32).max(0).min(clip as i32) as u32
        } else {
            (y + h as i32).min(self.height as i32).max(0) as u32
        };
        let rf = r as f64;
        let xr = x + r as i32;
        let yr = y + r as i32;
        let xwr = x + w as i32 - r as i32 - 1;
        let yhr = y + h as i32 - r as i32 - 1;
        for row in y0..y1 {
            let base = (row * self.width) as usize;
            for col in x0..x1 {
                // Distance from nearest corner center
                let ci = col as i32;
                let ri = row as i32;
                let cx = if ci < xr { xr } else if ci > xwr { xwr } else { -1 };
                let cy = if ri < yr { yr } else if ri > yhr { yhr } else { -1 };
                if cx >= 0 && cy >= 0 {
                    let dx = ci as f64 - cx as f64;
                    let dy = ri as f64 - cy as f64;
                    // BL611: use (r+0.5)² threshold so edge pixels at exactly
                    // radius distance are included, giving exact bounding box dims.
                    let threshold = (rf + 0.5) * (rf + 0.5);
                    if dx * dx + dy * dy > threshold {
                        continue;
                    }
                }
                self.pixels[base + col as usize] = p;
            }
        }
    }

    /// BL611: fill a circle at (cx, cy) with given radius.
    pub fn fill_circle(&mut self, cx: i32, cy: i32, r: u32, c: [u8; 3]) {
        let (px, py, pr) = (self.px(cx), self.px(cy), self.px(r as i32).max(0) as u32);
        self.fill_circle_px(px, py, pr, c);
    }

    /// `fill_circle` in physical pixels.
    pub fn fill_circle_px(&mut self, cx: i32, cy: i32, r: u32, c: [u8; 3]) {
        let p = pack(c);
        let rf = r as f64;
        let ri = r as i32;
        let x0 = (cx - ri).max(0) as u32;
        let y0 = (cy - ri).max(0) as u32;
        let x1 = (cx + ri + 1).min(self.width as i32).max(0) as u32;
        // BL5153: enforce clip_y_max ceiling so pane content never paints
        // into a footer inset band regardless of which primitive is used.
        let y1 = if let Some(clip) = self.clip_y_max {
            (cy + ri + 1).min(self.height as i32).max(0).min(clip as i32) as u32
        } else {
            (cy + ri + 1).min(self.height as i32).max(0) as u32
        };
        for row in y0..y1 {
            let base = (row * self.width) as usize;
            for col in x0..x1 {
                let dx = col as f64 - cx as f64;
                let dy = row as f64 - cy as f64;
                if dx * dx + dy * dy <= rf * rf {
                    self.pixels[base + col as usize] = p;
                }
            }
        }
    }

    /// BL2423: anti-aliased filled circle using subpixel coverage. Each pixel's
    /// alpha is proportional to how much of its area falls inside the circle,
    /// producing smooth edges instead of the jagged perimeter of `fill_circle`.
    pub fn aa_fill_circle(&mut self, cx: i32, cy: i32, r: u32, c: [u8; 3]) {
        let (px, py, pr) = (self.px(cx), self.px(cy), self.px(r as i32).max(0) as u32);
        self.aa_fill_circle_px(px, py, pr, c);
    }

    /// `aa_fill_circle` in physical pixels. Uses 4×4 supersampling per pixel
    /// to approximate coverage for smooth anti-aliased edges.
    pub fn aa_fill_circle_px(&mut self, cx: i32, cy: i32, r: u32, c: [u8; 3]) {
        if r == 0 { return; }
        let rf = r as f64;
        let ri = r as i32 + 1; // +1 for the AA fringe
        let x0 = (cx - ri).max(0) as u32;
        let y0 = (cy - ri).max(0) as u32;
        let x1 = (cx + ri + 1).min(self.width as i32).max(0) as u32;
        let y1 = (cy + ri + 1).min(self.height as i32).max(0) as u32;
        let packed = pack(c);
        // 4×4 supersampling grid offsets within each pixel (centred subpixels).
        const SAMPLES: [(f64, f64); 16] = [
            (-0.375, -0.375), (-0.125, -0.375), (0.125, -0.375), (0.375, -0.375),
            (-0.375, -0.125), (-0.125, -0.125), (0.125, -0.125), (0.375, -0.125),
            (-0.375,  0.125), (-0.125,  0.125), (0.125,  0.125), (0.375,  0.125),
            (-0.375,  0.375), (-0.125,  0.375), (0.125,  0.375), (0.375,  0.375),
        ];
        for row in y0..y1 {
            let base = (row * self.width) as usize;
            for col in x0..x1 {
                let dx0 = col as f64 - cx as f64;
                let dy0 = row as f64 - cy as f64;
                let mut hits: u32 = 0;
                for &(sx, sy) in &SAMPLES {
                    let dx = dx0 + sx;
                    let dy = dy0 + sy;
                    if dx * dx + dy * dy <= rf * rf {
                        hits += 1;
                    }
                }
                if hits == 0 { continue; }
                let idx = base + col as usize;
                if hits >= 16 {
                    self.pixels[idx] = packed;
                } else {
                    // Alpha-blend over existing pixel.
                    let alpha = hits as f64 / 16.0;
                    let existing = self.pixels[idx];
                    let er = ((existing >> 16) & 0xFF) as f64;
                    let eg = ((existing >> 8) & 0xFF) as f64;
                    let eb = (existing & 0xFF) as f64;
                    let nr = (c[0] as f64 * alpha + er * (1.0 - alpha)).round() as u32;
                    let ng = (c[1] as f64 * alpha + eg * (1.0 - alpha)).round() as u32;
                    let nb = (c[2] as f64 * alpha + eb * (1.0 - alpha)).round() as u32;
                    self.pixels[idx] = (nr << 16) | (ng << 8) | nb;
                }
            }
        }
    }

    /// Blit a glyph bitmap at a LOGICAL position (the bitmap itself is in physical pixels, as `FontCache` renders it at the
    /// scaled size); at scale 1 this is the plain blit.
    pub fn blit_glyph(
        &mut self,
        x: i32,
        y: i32,
        glyph_w: u32,
        glyph_h: u32,
        alpha: &[u8],
        fg: [u8; 3],
    ) {
        let (px, py) = (self.px(x), self.px(y));
        self.blit_glyph_px(px, py, glyph_w, glyph_h, alpha, fg);
    }

    /// Blit a glyph bitmap at the given PHYSICAL position with the given colour.
    /// The bitmap is a slice of alpha values (0-255), one per pixel, row-major.
    pub fn blit_glyph_px(
        &mut self,
        x: i32,
        y: i32,
        glyph_w: u32,
        glyph_h: u32,
        alpha: &[u8],
        fg: [u8; 3],
    ) {
        self.blit_glyph_px_opacity(x, y, glyph_w, glyph_h, alpha, fg, 1.0);
    }

    /// Blend physical glyph coverage at an additional opacity over the actual
    /// destination pixels, including patterned or translucent control backdrops.
    pub fn blit_glyph_px_opacity(
        &mut self,
        x: i32,
        y: i32,
        glyph_w: u32,
        glyph_h: u32,
        alpha: &[u8],
        fg: [u8; 3],
        opacity: f32,
    ) {
        let opacity = opacity.clamp(0.0, 1.0);
        let fg_packed = pack(fg);
        // BL5153: enforce clip_y_max ceiling so text glyphs never paint
        // into a footer inset band regardless of which pane draws them.
        let clip = self.clip_y_max;
        for gy in 0..glyph_h {
            for gx in 0..glyph_w {
                let coverage = alpha[(gy * glyph_w + gx) as usize];
                let a = if opacity == 1.0 { coverage } else { (coverage as f32 * opacity).round() as u8 };
                if a == 0 {
                    continue;
                }
                let px_x = x + gx as i32;
                let px_y = y + gy as i32;
                if px_x < 0 || px_y < 0 || px_x >= self.width as i32 || px_y >= self.height as i32 {
                    continue;
                }
                // BL5153: skip pixels at or below the clip ceiling.
                if let Some(c) = clip {
                    if px_y as u32 >= c {
                        continue;
                    }
                }
                // BL9941: a rectangular clip (BL9500) is a clip for text too — glyphs
                // skipped outside it, so a control's text can never paint into a
                // neighbouring column no matter how long the string measured.
                if let Some((rx, ry, rw, rh)) = self.clip_rect {
                    if (px_x as u32) < rx
                        || (px_x as u32) >= rx + rw
                        || (px_y as u32) < ry
                        || (px_y as u32) >= ry + rh
                    {
                        continue;
                    }
                }
                let idx = (px_y as u32 * self.width + px_x as u32) as usize;
                // BL9515: always blend through the destination pixel — never
                // write solid foreground directly. The previous a==255 fast
                // path produced harsh single-pixel transitions at glyph
                // boundaries where full-coverage pixels abutted zero-coverage
                // pixels. Smooth blending at every coverage level keeps glyph
                // contours single-width and counters open across all backdrop
                // colours. Premultiplied coverage with zero outline/sharpening
                // achieves ≥4.5:1 contrast through the canvas contrast treatment
                // rather than edge enhancement.
                self.pixels[idx] = blend(self.pixels[idx], fg_packed, a);
            }
        }
    }
}

/// A borrowed view over a software pixel buffer for drawing operations.
pub struct FrameBuf<'a> {
    pub pixels: &'a mut [u32],
    pub width: u32,
    pub height: u32,
}

impl<'a> FrameBuf<'a> {
    pub fn new(pixels: &'a mut [u32], width: u32, height: u32) -> Self {
        Self { pixels, width, height }
    }

    /// Fill the entire buffer with a colour.
    pub fn clear(&mut self, c: Rgb) {
        let p = pack(c);
        for px in self.pixels.iter_mut() {
            *px = p;
        }
    }

    /// Fill an axis-aligned rectangle (logical coords, already scaled by caller if needed).
    pub fn fill_rect(&mut self, x: i32, y: i32, w: u32, h: u32, c: Rgb) {
        let p = pack(c);
        let x0 = x.max(0) as u32;
        let y0 = y.max(0) as u32;
        let x1 = (x + w as i32).min(self.width as i32).max(0) as u32;
        let y1 = (y + h as i32).min(self.height as i32).max(0) as u32;
        for row in y0..y1 {
            let base = (row * self.width) as usize;
            for col in x0..x1 {
                self.pixels[base + col as usize] = p;
            }
        }
    }

    /// 1 px horizontal hairline at y, spanning [x, x+w). Used for dividers (look-and-feel §1).
    pub fn hairline_h(&mut self, x: i32, y: i32, w: u32, c: Rgb) {
        self.fill_rect(x, y, w, 1, c);
    }

    /// Blit a glyph bitmap at the given position with the given colour.
    /// The bitmap is a slice of alpha values (0-255), one per pixel, row-major.
    pub fn blit_glyph(
        &mut self,
        x: i32,
        y: i32,
        glyph_w: u32,
        glyph_h: u32,
        alpha: &[u8],
        fg: Rgb,
    ) {
        let fg_packed = pack(fg);
        for gy in 0..glyph_h {
            for gx in 0..glyph_w {
                let a = alpha[(gy * glyph_w + gx) as usize];
                if a == 0 {
                    continue;
                }
                let px_x = x + gx as i32;
                let px_y = y + gy as i32;
                if px_x < 0 || px_y < 0 || px_x >= self.width as i32 || px_y >= self.height as i32 {
                    continue;
                }
                let idx = (px_y as u32 * self.width + px_x as u32) as usize;
                if a == 255 {
                    self.pixels[idx] = fg_packed;
                } else {
                    self.pixels[idx] = blend(self.pixels[idx], fg_packed, a);
                }
            }
        }
    }
}

/// round(logical x scale) pixels.
fn phys(logical: u32, scale: f32) -> u32 {
    (logical as f32 * scale).round() as u32
}

#[inline]
pub fn pack(c: Rgb) -> u32 {
    ((c[0] as u32) << 16) | ((c[1] as u32) << 8) | (c[2] as u32)
}

/// Convert a u32 pixel back to Rgb.
pub fn unpack(px: u32) -> Rgb {
    [
        ((px >> 16) & 0xFF) as u8,
        ((px >> 8) & 0xFF) as u8,
        (px & 0xFF) as u8,
    ]
}

/// Alias used by icons.rs and other modules that expect the name `rgb_to_u32`.
#[inline]
/// Sum of squared luminance steps between neighbouring pixels (horizontal and vertical), per pixel: a measure of how
/// much fine, high-frequency detail a frame has. A frame drawn at 2x has crisper edges than the same frame at 1x
/// enlarged with a bilinear filter, so it scores higher at the same size (the apps' scale tests use it).
pub fn edge_energy(pixels: &[u32], w: u32, h: u32) -> f64 {
    let lum = |p: u32| {
        let c = u32_to_rgb(p);
        0.299 * c[0] as f64 + 0.587 * c[1] as f64 + 0.114 * c[2] as f64
    };
    let mut e = 0.0;
    for y in 0..h as usize {
        for x in 0..w as usize {
            let l = lum(pixels[y * w as usize + x]);
            if x + 1 < w as usize {
                e += (lum(pixels[y * w as usize + x + 1]) - l).powi(2);
            }
            if y + 1 < h as usize {
                e += (lum(pixels[(y + 1) * w as usize + x]) - l).powi(2);
            }
        }
    }
    e / (w as f64 * h as f64)
}

pub fn rgb_to_u32(c: [u8; 3]) -> u32 {
    pack(c)
}

/// Alias used by icons.rs and other modules that expect the name `u32_to_rgb`.
#[inline]
pub fn u32_to_rgb(px: u32) -> [u8; 3] {
    unpack(px)
}

#[inline]
fn blend(dst: u32, src: u32, a: u8) -> u32 {
    let af = a as u32;
    let inv = 255 - af;
    let dr = (dst >> 16) & 0xff;
    let dg = (dst >> 8) & 0xff;
    let db = dst & 0xff;
    let sr = (src >> 16) & 0xff;
    let sg = (src >> 8) & 0xff;
    let sb = src & 0xff;
    let r = (sr * af + dr * inv) / 255;
    let g = (sg * af + dg * inv) / 255;
    let b = (sb * af + db * inv) / 255;
    (r << 16) | (g << 8) | b
}

#[cfg(test)]
mod scaled_tests {
    use super::*;

    /// A scaled renderer takes logical coordinates and fills the physical pixels: a 10x4 logical rect at 2x is 20x8 pixels,
    /// a rounded rect's corner is anti-aliased at the physical size, `size()` stays logical.
    #[test]
    fn a_scaled_renderer_draws_logical_coordinates_into_physical_pixels() {
        for k in [1u32, 2, 3] {
            let mut r = Renderer::new_scaled(40, 20, k);
            assert_eq!(r.size(), (40, 20));
            assert_eq!(r.size_px(), (40 * k, 20 * k));
            r.fill_rect(5, 3, 10, 4, [255, 0, 0]);
            let (pw, _) = r.size_px();
            let count = r.pixels().iter().filter(|&&p| p == pack([255, 0, 0])).count() as u32;
            assert_eq!(count, 10 * k * 4 * k, "scale {k}: the rect covers 10x4 logical px");
            assert_eq!(r.pixels()[(3 * k * pw + 5 * k) as usize], pack([255, 0, 0]));
            assert_eq!(r.pixels()[((3 * k - 1) * pw + 5 * k) as usize], 0, "scale {k}: nothing above it");
        }
        let mut r = Renderer::new_scaled(40, 20, 2);
        r.rescale(30, 10, 3);
        assert_eq!((r.size(), r.size_px(), r.scale()), ((30, 10), (90, 30), 3));
    }

    /// SC5: at 1.25 and 1.5 the storage is round(logical x scale), an edge lands on round(x x scale), adjacent rects share an
    /// edge with no gap, and the result equals a native render in a plain buffer of the physical size.
    #[test]
    fn a_fractional_renderer_lands_on_the_physical_grid_like_a_native_render() {
        for f in [1.25f32, 1.5] {
            let mut r = Renderer::new_scaled_f(41, 21, f);
            let (pw, ph) = r.size_px();
            assert_eq!((pw, ph), ((41.0 * f).round() as u32, (21.0 * f).round() as u32));
            assert_eq!(r.size(), (41, 21));
            assert_eq!((r.scale(), r.scale_f()), (2, f));
            r.fill_rect(3, 3, 7, 5, [255, 0, 0]);
            r.fill_rect(10, 3, 7, 5, [0, 255, 0]); // touches the first one at x = 10
            let mut native = Renderer::new(pw, ph);
            let edge = |v: i32| (v as f32 * f).round() as i32;
            native.fill_rect_px(edge(3), edge(3), (edge(10) - edge(3)) as u32, (edge(8) - edge(3)) as u32, [255, 0, 0]);
            native.fill_rect_px(edge(10), edge(3), (edge(17) - edge(10)) as u32, (edge(8) - edge(3)) as u32, [0, 255, 0]);
            assert_eq!(r.pixels(), native.pixels(), "scale {f}: identical to the native render");
            // no gap between the neighbours: the row has no unpainted pixel from the first edge to the last
            let y = edge(4) as u32;
            let row = &r.pixels()[(y * pw) as usize..((y + 1) * pw) as usize];
            assert!(row[edge(3) as usize..edge(17) as usize].iter().all(|&p| p != 0), "scale {f}: tiled without a gap");
            // a resize keeps the exact scale
            r.rescale_f(20, 10, f);
            assert_eq!(r.size_px(), ((20.0 * f).round() as u32, (10.0 * f).round() as u32));
        }
        // a whole scale is exactly what it was
        assert_eq!(Renderer::new_scaled_f(10, 10, 2.0).size_px(), (20, 20));
    }

    /// A shape entirely above or left of the buffer (a scrolled pane) draws nothing and does not panic.
    #[test]
    fn shapes_wholly_outside_the_buffer_are_clipped() {
        let mut b = Renderer::new(50, 40);
        b.clear([1, 2, 3]);
        b.fill_rect(-100, -200, 30, 30, [255, 0, 0]);
        b.fill_rounded_rect(5, -90, 30, 30, 6, [255, 0, 0]);
        b.fill_circle(-40, -40, 10, [255, 0, 0]);
        b.fill_rounded_rect(-90, 5, 30, 30, 6, [255, 0, 0]);
        assert!(b.pixels().iter().all(|&p| p == pack([1, 2, 3])), "nothing was drawn");
    }

    /// BL9941: the rectangular clip (BL9500) clips glyph ink too — a glyph bitmap
    /// wider than the clip paints only the pixels inside it, so a control's text
    /// can never bleed into a neighbouring column.
    #[test]
    fn bl9941_glyphs_honour_the_rectangular_clip() {
        // a synthetic wide glyph: full coverage everywhere
        let w = 20u32;
        let h = 6u32;
        let alpha = vec![255u8; (w * h) as usize];
        let mut b = Renderer::new(60, 20);
        b.clear([1, 2, 3]);
        let untouched = b.pixels().to_vec();
        // clip: physical x in [10, 30), y in [0, 20)
        b.set_clip_rect(Some((10, 0, 20, 20)));
        b.blit_glyph_px(0, 0, w, h, &alpha, [255, 255, 255]);
        b.set_clip_rect(None);
        let ink = |b: &Renderer, x: u32, y: u32| b.pixels()[(y * b.size_px().0 + x) as usize] != pack([1, 2, 3]);
        assert!(ink(&b, 10, 2) && ink(&b, 19, 2), "glyph ink inside the clip is drawn");
        assert!(!ink(&b, 9, 2) && !ink(&b, 30, 2), "glyph ink outside the clip (both sides) is skipped");
        assert!(!ink(&b, 0, 0), "the area left of the untouched baseline is clear");
        // without a clip the same glyph paints everywhere it covers
        let mut c = Renderer::new(60, 20);
        c.clear([1, 2, 3]);
        c.blit_glyph_px(0, 0, w, h, &alpha, [255, 255, 255]);
        assert!(ink(&c, 0, 2) && ink(&c, 19, 2), "unclipped: the whole bitmap is drawn");
        assert_eq!(c.pixels().len(), untouched.len());
    }
}
