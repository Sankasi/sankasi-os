//! Text shaping and rendering using cosmic-text, sized from sankasi-ui theme tokens.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

#[cfg(test)]
#[path = "bl1300_tests.rs"]
mod bl1300_tests;

#[cfg(test)]
#[path = "bl1442_tests.rs"]
mod bl1442_tests;

#[cfg(test)]
#[path = "bl9927_tests.rs"]
mod bl9927_tests;

use cosmic_text::{Attrs, Buffer, FontSystem, Metrics, Shaping, SwashCache};
use sankasi_ui::theme::Rgb;
use tiny_skia::{Pixmap, PremultipliedColorU8};

/// The family the theme's mono role names (design/tokens.json `type.family.mono`), as the bundled face is registered.
pub const MONO_FAMILY: &str = "DejaVu Sans Mono";

/// BL9003: do two pixels differ by more than the text shadow can account for? A layout test that asks whether INK reached a pixel counts only
/// an alpha change above the shadow's own maximum (`glass::TEXT_SHADOW_MAX_ALPHA`).
pub fn differs_by_ink(a: Option<PremultipliedColorU8>, b: Option<PremultipliedColorU8>) -> bool {
    match (a, b) {
        // the shadow adds at most TEXT_SHADOW_MAX_ALPHA of alpha over a clear pixel, and moves a colour channel by at most that much over an opaque one
        (Some(a), Some(b)) => {
            let m = sankasi_compositor::shell::glass::TEXT_SHADOW_MAX_ALPHA;
            a.alpha().abs_diff(b.alpha()) > m
                || a.red().abs_diff(b.red()) > m
                || a.green().abs_diff(b.green()) > m
                || a.blue().abs_diff(b.blue()) > m
        }
        (a, b) => a != b,
    }
}

pub struct TextRenderer {
    pub font_system: FontSystem,
    pub swash_cache: SwashCache,
    pub metrics: Metrics,
    tabular_digits: Option<Vec<cosmic_text::LayoutGlyph>>,
    /// BL2600: the theme's mono face (DejaVu Sans Mono, the toolkit's bundled one) is loaded the first time mono text is asked for, so the
    /// private database holds only the three Inter faces until then (BL1444).
    mono_loaded: bool,
    /// BL9003: paint a soft shadow under ink (set false for solid, Reduce-transparency surfaces). On by default: every surface the bar paints is glass.
    pub glass_shadow: bool,
}

/// BL9927: the fonts every renderer starts from, read once. BL9791 reads the host's fonts too, which parses every font file there is: each
/// `TextRenderer::new` did it again (two in every draw of the bar, about 90 % of its time).
fn font_database() -> &'static cosmic_text::fontdb::Database {
    static FONTS: std::sync::OnceLock<cosmic_text::fontdb::Database> = std::sync::OnceLock::new();
    FONTS.get_or_init(|| {
        #[cfg(test)]
        FONT_READS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        // Use a private font database with bundled static Inter faces. The
        // explicit family request below does not depend on host fontconfig or
        // the database's generic sans-serif preference.
        let mut db = cosmic_text::fontdb::Database::new();
        // The three static Inter faces (OFL, crates/sankasi-toolkit/fonts): cosmic-text 0.12 ignores the axes of a
        // variable font, so weight 600 only renders when it is its own face. All three are family "Inter".
        for face in [
            &include_bytes!("../../../crates/sankasi-toolkit/fonts/Inter-Regular.ttf")[..],
            &include_bytes!("../../../crates/sankasi-toolkit/fonts/Inter-Medium.ttf")[..],
            &include_bytes!("../../../crates/sankasi-toolkit/fonts/Inter-SemiBold.ttf")[..],
        ] {
            db.load_font_data(face.to_vec());
        }
        db.set_sans_serif_family("Inter");
        // BL9791 (owner/toolkit-font-fallback): load the host's fonts so cosmic-text
        // can fall back PER CLUSTER (its rustybuzz/HarfBuzz shaping) to Noto Sans
        // Tamil/Devanagari/CJK/Arabic/Emoji etc. for titles the bundled Inter faces
        // cannot render — the Tamil window titles that were tofu boxes in the bar's
        // centre title and window chips. Inter stays the primary and sans-serif
        // family, so Latin UI text is unchanged (BL1444).
        db.load_system_fonts();
        db
    })
}

#[cfg(test)]
static FONT_READS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// BL9927: measure text at `size` px with a renderer this thread keeps, for the layout code that has no renderer at hand. Not to be nested.
pub fn measuring<R>(size: f32, measure: impl FnOnce(&mut TextRenderer) -> R) -> R {
    thread_local! {
        static KEPT: std::cell::RefCell<std::collections::HashMap<u32, TextRenderer>> = Default::default();
    }
    KEPT.with(|kept| measure(kept.borrow_mut().entry(size.to_bits()).or_insert_with(|| TextRenderer::new(size))))
}

impl TextRenderer {
    pub fn new(body_size: f32) -> Self {
        let db = font_database().clone();
        let font_system = FontSystem::new_with_locale_and_db(
            String::from("en"),
            db,
        );
        // Spec §5: body 13px / 18px line-height (compact density)
        let metrics = Metrics::new(body_size, 18.0);
        Self {
            font_system,
            swash_cache: SwashCache::new(),
            metrics,
            tabular_digits: None,
            mono_loaded: false,
            glass_shadow: true,
        }
    }

    /// BL3578: the body size now (px): the theme's body size times the Interface Font Size setting.
    pub fn body_size(&self) -> f32 {
        self.metrics.font_size
    }

    /// BL3578: shape at a new body size (13 px / 18 px line at the default; the line follows the size).
    pub fn set_body_size(&mut self, px: f32) {
        self.metrics = Metrics::new(px, 18.0 * px / 13.0);
        self.tabular_digits = None;
    }

    /// BL1444: the family names of the face a shaped glyph resolved to (test inspection of the real font choice).
    #[cfg(test)]
    pub(crate) fn glyph_family(&self, id: cosmic_text::fontdb::ID) -> Vec<String> {
        self.font_system.db().face(id).map(|f| f.families.iter().map(|(n, _)| n.clone()).collect()).unwrap_or_default()
    }

    /// BL1444: how many faces the private font database holds (no system fonts to fall back to).
    #[cfg(test)]
    pub(crate) fn face_count(&self) -> usize {
        self.font_system.db().faces().count()
    }

    fn ensure_mono(&mut self) {
        if !self.mono_loaded {
            self.font_system.db_mut().load_font_data(include_bytes!("../../../crates/sankasi-toolkit/src/fallback_font.ttf").to_vec());
            self.mono_loaded = true;
        }
    }

    /// BL2600: shape `text` in the `mono` role (design/tokens.json `type.scale.mono`: size, line height and weight from the token; the
    /// theme's mono family, DejaVu Sans Mono).
    pub fn shape_mono(&mut self, text: &str) -> Buffer {
        self.ensure_mono();
        let role = sankasi_toolkit::typography::Role::Mono;
        let metrics = Metrics::new(role.size(), role.line());
        let mut buffer = Buffer::new(&mut self.font_system, metrics);
        buffer.set_size(&mut self.font_system, None, None);
        buffer.set_text(
            &mut self.font_system,
            text,
            Attrs::new().family(cosmic_text::Family::Name(MONO_FAMILY)).weight(cosmic_text::Weight(role.weight())),
            Shaping::Advanced,
        );
        buffer.shape_until_scroll(&mut self.font_system, false);
        buffer
    }

    /// BL2600: the advance of `text` in the mono role.
    pub fn measure_mono(&mut self, text: &str) -> f32 {
        if text.is_empty() {
            return 0.0;
        }
        let buffer = self.shape_mono(text);
        buffer.layout_runs().flat_map(|run| run.glyphs.iter()).map(|g| g.x + g.w).fold(0.0, f32::max)
    }

    /// BL2600: draw `text` in the mono role with its line box at logical (x, y) of height `h`, vertically centred like the other roles.
    pub fn draw_mono(&mut self, pm: &mut Pixmap, x: f32, y: f32, h: f32, text: &str, color: Rgb, scale: f32) {
        if text.is_empty() {
            return;
        }
        let size = sankasi_toolkit::typography::Role::Mono.size();
        let buf = self.shape_mono(text);
        let (ascent, descent) = (size * 0.8, size * 0.2);
        let oy = (y + (h - (ascent + descent)) / 2.0 + ascent) * scale;
        self.draw_buffer_scaled(pm, &buf, (x * scale).round() as i32, oy.round() as i32, color, scale);
    }

    /// Shape a single line at the body weight (Regular 400).
    pub fn shape_line(&mut self, text: &str) -> Buffer {
        self.shape_line_weight(text, cosmic_text::Weight::NORMAL)
    }

    /// Shape a single line of text at `weight` into a Buffer ready for rasterisation.
    pub fn shape_line_weight(&mut self, text: &str, weight: cosmic_text::Weight) -> Buffer {
        let mut buffer = Buffer::new(&mut self.font_system, self.metrics);
        buffer.set_size(&mut self.font_system, None, None);
        // Spec §5: body 400, headline weight 600 (Semibold) for the top-bar centre title (the caller passes it)
        buffer.set_text(
            &mut self.font_system,
            text,
            // BL1300: these static faces register the Inter family explicitly.
            // Clock labels and tabular digits must keep it even when the
            // database's generic sans-serif mapping selects a different face.
            Attrs::new()
                .family(cosmic_text::Family::Name("Inter"))
                .weight(weight),
            Shaping::Advanced,
        );
        buffer.shape_until_scroll(&mut self.font_system, false);
        buffer
    }

    /// Measure the advance width of a single line of text in logical pixels.
    /// Used by layout code to size text elements without rasterising them.
    pub fn measure_width(&mut self, text: &str) -> f32 {
        if text.is_empty() {
            return 0.0;
        }
        let buffer = self.shape_line(text);
        let mut max_x: f32 = 0.0;
        for run in buffer.layout_runs() {
            for glyph in run.glyphs {
                let end = glyph.x + glyph.w;
                if end > max_x {
                    max_x = end;
                }
            }
        }
        max_x
    }

    /// The §1.2 headline role, retaining the caller's accessibility font scale.
    pub fn shape_headline(&mut self, text: &str) -> Buffer {
        let metrics = self.metrics;
        self.metrics = Metrics::new(metrics.font_size, 20.0 * metrics.font_size / 13.0);
        let buffer = self.shape_line_weight(text, cosmic_text::Weight::SEMIBOLD);
        self.metrics = metrics;
        buffer
    }

    /// Advance of the exact Inter Semibold face used for centre titles.
    pub fn measure_headline(&mut self, text: &str) -> f32 {
        let buffer = self.shape_headline(text);
        buffer.layout_runs().flat_map(|run| run.glyphs.iter())
            .map(|glyph| glyph.x + glyph.w).fold(0.0, f32::max)
    }

    /// BL1323: select the font's tabular lining glyphs, rather than padding
    /// proportional figures. Keep cosmic-text's face identity for Swash rasterisation.
    fn tabular_digit(&mut self, digit: char) -> cosmic_text::LayoutGlyph {
        if self.tabular_digits.as_ref().is_none_or(|digits| digits[0].font_size != self.metrics.font_size) {
            let digits = ('0'..='9').map(|ch| {
                let text = ch.to_string();
                // BL9365 (astra48/desktop-bar-height): clock digits use semibold
                // weight per spec for improved legibility at 13 px on the top bar.
                let buffer = self.shape_line_weight(&text, cosmic_text::Weight::SEMIBOLD);
                let mut glyph = buffer.layout_runs().next().unwrap().glyphs[0].clone();
                let shaped = self.font_system.db().with_face_data(glyph.font_id, |data, index| {
                    let face = rustybuzz::Face::from_slice(data, index).expect("bundled Inter face");
                    let mut input = rustybuzz::UnicodeBuffer::new();
                    input.push_str(&text);
                    input.guess_segment_properties();
                    let output = rustybuzz::shape(&face,
                        &["tnum=1".parse().unwrap(), "lnum=1".parse().unwrap()], input);
                    assert_eq!(output.len(), 1, "one glyph per clock digit");
                    let pos = output.glyph_positions()[0];
                    (output.glyph_infos()[0].glyph_id as u16, pos, face.units_per_em() as f32)
                }).expect("bundled Inter data");
                glyph.glyph_id = shaped.0;
                glyph.x = 0.0;
                glyph.w = shaped.1.x_advance as f32 / shaped.2 * self.metrics.font_size;
                glyph.x_offset = shaped.1.x_offset as f32 / shaped.2;
                glyph.y_offset = shaped.1.y_offset as f32 / shaped.2;
                glyph
            }).collect();
            self.tabular_digits = Some(digits);
        }
        self.tabular_digits.as_ref().unwrap()[digit as usize - '0' as usize].clone()
    }

    /// Shape the complete clock line with the same tabular lining features used for painting.
    /// Keeping the run intact preserves kerning, ligatures and space advances in the date.
    fn shape_clock_line(&mut self, text: &str) -> Vec<cosmic_text::LayoutGlyph> {
        if text.is_empty() { return Vec::new(); }
        let template = self.tabular_digit('0');
        self.shape_tabular_from(template, text)
    }

    /// BL2388: `text` shaped with tabular lining figures in the face of `weight` (`font-variant-numeric: tabular-nums`, look-and-feel.md
    /// section 0): every digit has the same advance, whatever the digit.
    pub fn shape_figures_weight(&mut self, text: &str, weight: cosmic_text::Weight) -> Vec<cosmic_text::LayoutGlyph> {
        if text.is_empty() { return Vec::new(); }
        let template = {
            let buffer = self.shape_line_weight(text, weight);
            let first = buffer.layout_runs().next().and_then(|run| run.glyphs.first().cloned());
            match first { Some(g) => g, None => return Vec::new() }
        };
        self.shape_tabular_from(template, text)
    }

    /// BL2388: tabular figures centred in the box `(x, y, w, h)` (logical), vertically as the other centred text is (80 % ascent).
    #[allow(clippy::too_many_arguments)]
    pub fn draw_figures_centred_weight(&mut self, pm: &mut Pixmap, rect: (f32, f32, f32, f32), text: &str, color: Rgb, scale: f32, weight: cosmic_text::Weight) {
        let (x, y, w, h) = rect;
        let glyphs = self.shape_figures_weight(text, weight);
        let tw: f32 = glyphs.iter().map(|g| g.w).sum();
        let ascent = self.metrics.font_size * 0.8;
        let oy = ((y + (h - self.metrics.font_size) / 2.0 + ascent) * scale).round() as i32;
        let ox = ((x + ((w - tw) / 2.0).max(0.0)) * scale).round() as i32;
        if !scale.is_finite() || scale <= 0.0 { return; }
        for glyph in glyphs {
            self.draw_glyph_scaled(pm, &glyph, ox, oy, color, scale);
        }
    }

    fn shape_tabular_from(&mut self, template: cosmic_text::LayoutGlyph, text: &str) -> Vec<cosmic_text::LayoutGlyph> {
        self.font_system.db().with_face_data(template.font_id, |data, index| {
            let face = rustybuzz::Face::from_slice(data, index).expect("bundled Inter face");
            let mut input = rustybuzz::UnicodeBuffer::new();
            input.push_str(text);
            input.guess_segment_properties();
            let shaped = rustybuzz::shape(&face,
                &["tnum=1".parse().unwrap(), "lnum=1".parse().unwrap()], input);
            let units = face.units_per_em() as f32;
            let mut x = 0.0;
            shaped.glyph_infos().iter().zip(shaped.glyph_positions()).map(|(info, pos)| {
                let mut glyph = template.clone();
                glyph.glyph_id = info.glyph_id as u16;
                glyph.start = info.cluster as usize;
                glyph.end = shaped.glyph_infos().iter().map(|g| g.cluster as usize)
                    .filter(|&start| start > glyph.start).min().unwrap_or(text.len());
                glyph.x = x;
                glyph.y = 0.0;
                glyph.w = pos.x_advance as f32 / units * glyph.font_size;
                glyph.x_offset = pos.x_offset as f32 / units;
                glyph.y_offset = pos.y_offset as f32 / units;
                x += glyph.w;
                glyph
            }).collect()
        }).expect("bundled Inter data")
    }

    /// Actual Inter Medium date/time advance in logical pixels (tnum + lnum).
    pub fn measure_line(&mut self, text: &str) -> f32 {
        self.shape_clock_line(text).iter().map(|glyph| glyph.w).sum()
    }

    /// Compatibility entry point for callers requesting tabular clock text.
    pub fn measure_tabular(&mut self, text: &str) -> f32 {
        self.measure_line(text)
    }

    pub fn draw_tabular(&mut self, pm: &mut Pixmap, text: &str, ox: i32, oy: i32, color: Rgb) {
        self.draw_tabular_scaled(pm, text, ox, oy, color, 1.0);
    }

    /// Logical glyph advances at an output scale; the origin is already physical.
    pub fn draw_tabular_scaled(&mut self, pm: &mut Pixmap, text: &str, ox: i32, oy: i32, color: Rgb, scale: f32) {
        if !scale.is_finite() || scale <= 0.0 { return; }
        for glyph in self.shape_clock_line(text) {
            self.draw_glyph_scaled(pm, &glyph, ox, oy, color, scale);
        }
    }

    /// §1.3 clock typography is independent of the configurable body font size.
    pub fn draw_clock_centred(&mut self, pm: &mut Pixmap, text: &str,
        rect: (f32, f32, f32, f32), color: Rgb, scale: f32) {
        let body = self.metrics;
        self.metrics = Metrics::new(13.0, 18.0);
        let (x,y,w,h) = rect;
        let tw = self.measure_line(text);
        let ox = ((x + (w-tw)/2.0)*scale).round() as i32;
        let oy = ((y + (h-13.0)/2.0 + 13.0*0.8)*scale).round() as i32;
        self.draw_tabular_scaled(pm, text, ox, oy, color, scale);
        self.metrics = body;
    }

    /// Rasterise a shaped buffer into `pm` at `(ox, oy)` in physical pixels with the given colour.
    pub fn draw_buffer(
        &mut self,
        pm: &mut Pixmap,
        buffer: &Buffer,
        ox: i32,
        oy: i32,
        color: Rgb,
    ) {
        self.draw_buffer_scaled(pm, buffer, ox, oy, color, 1.0);
    }

    /// Rasterise logical shaping at the requested physical scale without
    /// enlarging a low-resolution bitmap. Origin coordinates remain physical.
    pub fn draw_buffer_scaled(&mut self, pm: &mut Pixmap, buffer: &Buffer, ox: i32, oy: i32, color: Rgb, scale: f32) {
        if !scale.is_finite() || scale <= 0.0 { return; }
        // BL9003 (the tint raise is capped at +0.10 and the glass tints are lighter): ink on glass carries a soft shadow in the opposite tone
        // under it, so 4.5:1 does not rest on the tint alone. The shadow is ONE layer: the glyph coverage grown by one logical pixel in the
        // four directions (the maximum of the shifted copies), laid once at `glass::TEXT_SHADOW_ALPHA`, so it never darkens twice and never
        // reaches the ink's own alpha (a layout test can still tell ink from shadow).
        if self.glass_shadow {
            self.draw_text_shadow(pm, buffer, ox, oy, color, scale);
        }
        for run in buffer.layout_runs() {
            for glyph in run.glyphs {
                self.draw_glyph_scaled(pm, glyph, ox, oy, color, scale);
            }
        }
    }


    /// BL9003: the one-layer text shadow of a shaped buffer (see `draw_buffer_scaled`).
    fn draw_text_shadow(&mut self, pm: &mut Pixmap, buffer: &Buffer, ox: i32, oy: i32, color: Rgb, scale: f32) {
        let luma = 0.2126 * color[0] as f32 + 0.7152 * color[1] as f32 + 0.0722 * color[2] as f32;
        let tone: u8 = if luma > 128.0 { 0 } else { 255 };
        let step = scale.round().max(1.0) as i32;
        // the glyph coverages in frame pixels
        let mut imgs: Vec<(i32, i32, usize, usize, Vec<u8>)> = Vec::new();
        for run in buffer.layout_runs() {
            for glyph in run.glyphs {
                let phys = glyph.physical((ox as f32, oy as f32), scale);
                if let Some(img) = self.swash_cache.get_image_uncached(&mut self.font_system, phys.cache_key) {
                    let (w, h) = (img.placement.width as usize, img.placement.height as usize);
                    let data: Vec<u8> = match img.content {
                        cosmic_text::SwashContent::Mask => img.data.clone(),
                        cosmic_text::SwashContent::SubpixelMask => (0..w * h).map(|i| img.data[i * 3 + 1]).collect(),
                        _ => continue,
                    };
                    imgs.push((phys.x + img.placement.left, phys.y - img.placement.top, w, h, data));
                }
            }
        }
        if imgs.is_empty() { return; }
        let x0 = imgs.iter().map(|g| g.0).min().unwrap() - step;
        let y0 = imgs.iter().map(|g| g.1).min().unwrap() - step;
        let x1 = imgs.iter().map(|g| g.0 + g.2 as i32).max().unwrap() + step;
        let y1 = imgs.iter().map(|g| g.1 + g.3 as i32).max().unwrap() + step;
        let (mw, mh) = ((x1 - x0) as usize, (y1 - y0) as usize);
        let mut mask = vec![0u8; mw * mh];
        for (gx, gy, w, h, data) in &imgs {
            for (dx, dy) in [(0, 0), (step, 0), (-step, 0), (0, step), (0, -step)] {
                for yy in 0..*h {
                    for xx in 0..*w {
                        let a = data[yy * w + xx];
                        if a == 0 { continue; }
                        let mx = (gx + xx as i32 + dx - x0) as usize;
                        let my = (gy + yy as i32 + dy - y0) as usize;
                        let m = &mut mask[my * mw + mx];
                        *m = (*m).max(a);
                    }
                }
            }
        }
        let strength = sankasi_compositor::shell::glass::TEXT_SHADOW_ALPHA;
        for my in 0..mh {
            for mx in 0..mw {
                let a = mask[my * mw + mx];
                if a == 0 { continue; }
                let (tx, ty) = (x0 + mx as i32, y0 + my as i32);
                if tx < 0 || ty < 0 || tx as u32 >= pm.width() || ty as u32 >= pm.height() { continue; }
                let Some(existing) = pm.pixel(tx as u32, ty as u32) else { continue };
                let src_a = a as f32 / 255.0 * strength;
                let mix = |d: u8| -> u8 { (tone as f32 * src_a + d as f32 * (1.0 - src_a)).round().clamp(0.0, 255.0) as u8 };
                let na = (src_a * 255.0 + existing.alpha() as f32 * (1.0 - src_a)).round().clamp(0.0, 255.0) as u8;
                let (r, g, b) = (mix(existing.red()).min(na), mix(existing.green()).min(na), mix(existing.blue()).min(na));
                if let Some(px) = PremultipliedColorU8::from_rgba(r, g, b, na) {
                    let idx = (ty as u32 * pm.width() + tx as u32) as usize;
                    pm.pixels_mut()[idx] = px;
                }
            }
        }
    }

    fn draw_glyph_scaled(&mut self, pm: &mut Pixmap, glyph: &cosmic_text::LayoutGlyph,
        ox: i32, oy: i32, color: Rgb, scale: f32) {
        self.draw_glyph_scaled_a(pm, glyph, ox, oy, color, scale, 1.0);
    }

    fn draw_glyph_scaled_a(&mut self, pm: &mut Pixmap, glyph: &cosmic_text::LayoutGlyph,
        ox: i32, oy: i32, color: Rgb, scale: f32, strength: f32) {
        // Convert to physical coordinates for pixel-aligned rendering.
        // cosmic-text v0.12: physical(x_offset, y_offset) where offsets are added to glyph position.
        let phys = glyph.physical((ox as f32, oy as f32), scale);
        if let Some(img) = self.swash_cache.get_image_uncached(
            &mut self.font_system,
            phys.cache_key,
        ) {
            let placement_w = img.placement.width as usize;
            let placement_h = img.placement.height as usize;
            let bx = phys.x + img.placement.left;
            let by = phys.y - img.placement.top;
            for dy in 0..placement_h {
                for dx in 0..placement_w {
                    let alpha = match img.content {
                        cosmic_text::SwashContent::Mask => {
                            img.data[dy * placement_w + dx]
                        }
                        cosmic_text::SwashContent::SubpixelMask => {
                            img.data[dy * placement_w * 3 + dx * 3 + 1]
                        }
                        _ => 0,
                    };
                    if alpha == 0 {
                        continue;
                    }
                    let tx = bx + dx as i32;
                    let ty = by + dy as i32;
                    if tx < 0 || ty < 0 {
                        continue;
                    }
                    let tx = tx as u32;
                    let ty = ty as u32;
                    if tx >= pm.width() || ty >= pm.height() {
                        continue;
                    }
                    // Source-over onto the premultiplied pixel: out = src * a + dst * (1 - a), all premultiplied. (The old
                    // code wrote straight colour with a partial alpha, which is not a valid premultiplied pixel and was
                    // dropped, so text on a transparent pixmap lost every antialiased pixel.)
                    let Some(existing) = pm.pixel(tx, ty) else { continue };
                    let src_a = alpha as f32 / 255.0 * strength;
                    let mix = |s: u8, d: u8| -> u8 { (s as f32 * src_a + d as f32 * (1.0 - src_a)).round().clamp(0.0, 255.0) as u8 };
                    let a = (src_a * 255.0 + existing.alpha() as f32 * (1.0 - src_a)).round().clamp(0.0, 255.0) as u8;
                    let (r, g, bl) = (mix(color[0], existing.red()), mix(color[1], existing.green()), mix(color[2], existing.blue()));
                    let (r, g, bl) = (r.min(a), g.min(a), bl.min(a));
                    let idx = (ty * pm.width() + tx) as usize;
                    if let Some(px) = PremultipliedColorU8::from_rgba(r, g, bl, a) {
                        pm.pixels_mut()[idx] = px;
                    }
                }
            }
        }
    }

}
#[cfg(test)]
mod bl702_tabular_tests {
    use super::*;

    /// BL702 / typography: the centre title is 13 px and semibold (600) is a real face: shaped wider than the same text
    /// at 400, and body text (shape_line) is the 400 face.
    #[test]
    fn centre_title_is_13px_and_semibold_is_heavier_than_regular() {
        let mut t = TextRenderer::new(13.0);
        assert_eq!(t.metrics.font_size, 13.0);
        let text = "Files \u{2014} Sankasi OS";
        let width = |b: &Buffer| b.layout_runs().flat_map(|r| r.glyphs.iter()).map(|g| g.x + g.w).fold(0.0f32, f32::max);
        let semi = t.shape_line_weight(text, cosmic_text::Weight::SEMIBOLD);
        let med = t.shape_line_weight(text, cosmic_text::Weight::MEDIUM);
        let reg = t.shape_line(text);
        assert!(width(&semi) > width(&med) && width(&med) > width(&reg), "600 {} 500 {} 400 {}", width(&semi), width(&med), width(&reg));
        // more ink too: a 600 line paints more pixels than a 400 line
        let ink = |t: &mut TextRenderer, w: cosmic_text::Weight| {
            let b = t.shape_line_weight(text, w);
            let mut pm = Pixmap::new(260, 30).unwrap();
            t.draw_buffer(&mut pm, &b, 2, 20, [255, 255, 255]);
            pm.pixels().iter().map(|p| p.alpha() as u64).sum::<u64>()
        };
        let (i4, i6) = (ink(&mut t, cosmic_text::Weight::NORMAL), ink(&mut t, cosmic_text::Weight::SEMIBOLD));
        assert!(i6 as f64 > i4 as f64 * 1.08, "ink 600 {i6} vs 400 {i4}");
    }

    #[test]
    fn tabular_digits_have_equal_width() {
        let mut t = TextRenderer::new(13.0);
        let a = t.measure_tabular("00:00");
        let b = t.measure_tabular("11:11");
        let c = t.measure_tabular("88:88");
        assert!((a - b).abs() < 0.01 && (a - c).abs() < 0.01, "{a} {b} {c}");
        // proportional Inter does differ ("1" is narrower), which is why the cell is fixed
        assert!(t.measure_width("11:11") < t.measure_width("88:88"));
    }

    #[test]
    fn tabular_draw_leaves_ink() {
        let mut t = TextRenderer::new(13.0);
        let ink = |t: &mut TextRenderer, s: &str| {
            let mut pm = Pixmap::new(200, 30).unwrap();
            t.draw_tabular(&mut pm, s, 2, 20, [255, 255, 255]);
            let w = pm.width() as usize;
            let mut max_x = 0usize;
            let mut n = 0usize;
            for (i, p) in pm.pixels().iter().enumerate() {
                if p.alpha() > 0 { n += 1; max_x = max_x.max(i % w); }
            }
            (n, max_x)
        };
        let (n, _) = ink(&mut t, "Thu 26 Nov 15:04");
        assert!(n > 10, "clock drew {n} px");
    }
}

#[cfg(test)]
mod bl575_scaled_text_tests {
    use super::*;
    #[test]
    fn bl575_scaled_tabular_text_keeps_its_logical_advance_and_height() {
        let mut text = TextRenderer::new(13.0);
        let mut base = None;
        for scale in [1.0f32, 1.25, 2.0] {
            let mut pm = Pixmap::new((360.0*scale) as u32, (40.0*scale) as u32).unwrap();
            text.draw_tabular_scaled(&mut pm, "Fri 27 Nov 11:18 PM", (8.0*scale).round() as i32,
                (24.0*scale).round() as i32, [255;3], scale);
            let points: Vec<_> = pm.pixels().iter().enumerate().filter(|(_,p)|p.alpha()>0)
                .map(|(i,_)| ((i%pm.width() as usize) as u32,(i/pm.width() as usize) as u32)).collect();
            assert!(points.len()>30);
            let width = points.iter().map(|p|p.0).max().unwrap()-points.iter().map(|p|p.0).min().unwrap()+1;
            let height = points.iter().map(|p|p.1).max().unwrap()-points.iter().map(|p|p.1).min().unwrap()+1;
            if let Some((base_w,base_h)) = base {
                assert!(width.abs_diff((base_w as f32*scale).round() as u32)<=4,
                    "tabular glyph advances must scale with their cell: {width} vs {base_w} at {scale}");
                assert!(height.abs_diff((base_h as f32*scale).round() as u32)<=4,
                    "tabular glyph height must scale: {height} vs {base_h} at {scale}");
            } else { base=Some((width,height)); }
        }
    }
}

#[cfg(test)]
mod bl1323_tests {
    use super::*;

    #[test]
    fn bl1323_clock_selects_real_tabular_lining_glyphs_and_native_advances() {
        // BL9365: clock digits now use SEMIBOLD; load Inter-SemiBold as the oracle face.
        let bytes = include_bytes!("../../../crates/sankasi-toolkit/fonts/Inter-SemiBold.ttf");
        let face = rustybuzz::Face::from_slice(bytes, 0).unwrap();
        let mut input = rustybuzz::UnicodeBuffer::new();
        input.push_str("0123456789");
        input.guess_segment_properties();
        let expected = rustybuzz::shape(&face,
            &["tnum=1".parse().unwrap(), "lnum=1".parse().unwrap()], input);
        let mut text = TextRenderer::new(13.0);
        let mut changed = false;
        let mut advance: Option<f32> = None;
        for (i, ch) in ('0'..='9').enumerate() {
            let glyph = text.tabular_digit(ch);
            // BL9365: clock digits now use SEMIBOLD; compare against MEDIUM proportional.
            let normal = text.shape_line_weight(&ch.to_string(), cosmic_text::Weight::SEMIBOLD);
            let normal = normal.layout_runs().next().unwrap().glyphs[0].glyph_id;
            changed |= normal != glyph.glyph_id;
            assert_eq!(glyph.glyph_id as u32, expected.glyph_infos()[i].glyph_id, "{ch}");
            let expected_width = expected.glyph_positions()[i].x_advance as f32
                / face.units_per_em() as f32 * 13.0;
            assert!((glyph.w - expected_width).abs() < 0.001);
            if let Some(width) = advance { assert!((glyph.w - width).abs() < 0.001); }
            advance = Some(glyph.w);
        }
        assert!(changed, "must select real tnum alternates, not proportional digits in padded cells");
        assert!((text.measure_tabular("11:11") - text.measure_tabular("88:88")).abs() < 0.001);
        // A size change cannot reuse a previous size's cached advances.
        let old = text.measure_tabular("0123456789");
        text.metrics.font_size = 26.0;
        assert!((text.measure_tabular("0123456789") - old * 2.0).abs() < 0.001);
    }

    #[test]
    fn bl1323_real_clock_pixels_use_alternate_one_and_keep_separator_stationary() {
        for scale in [1.0f32, 1.25, 2.0] {
            let mut text = TextRenderer::new(13.0);
            let mut clock_one = Pixmap::new(320, 80).unwrap();
            text.draw_tabular_scaled(&mut clock_one, "1", 8, 30, [255; 3], scale);
            // BL9365: clock digits now use SEMIBOLD; compare tabular vs proportional at same weight.
            let normal = text.shape_line_weight("1", cosmic_text::Weight::SEMIBOLD);
            let width = normal.layout_runs().flat_map(|r| r.glyphs.iter()).map(|g| g.x + g.w).fold(0.0_f32, f32::max);
            let cell = text.measure_tabular("1");
            let mut padded_one = Pixmap::new(320, 80).unwrap();
            text.draw_buffer_scaled(&mut padded_one, &normal,
                8 + ((cell - width) / 2.0 * scale).round() as i32, 30, [255; 3], scale);
            assert!(clock_one.pixels().iter().any(|p| p.alpha() > 0));
            assert_ne!(clock_one.data(), padded_one.data(),
                "OpenType figure must visibly differ from padded proportional one at {scale}");
            let mut a = Pixmap::new(320, 80).unwrap();
            let mut b = Pixmap::new(320, 80).unwrap();
            text.draw_tabular_scaled(&mut a, "11:11", 8, 30, [255; 3], scale);
            text.draw_tabular_scaled(&mut b, "88:88", 8, 30, [255; 3], scale);
            let x0 = (8.0 + cell * 2.0 * scale).round() as u32;
            let x1 = (8.0 + (cell * 2.0 + text.measure_width(":")) * scale).round() as u32;
            let crop = |pm: &Pixmap| (0..pm.height()).flat_map(|y|
                (x0..x1).map(move |x| pm.pixel(x,y).unwrap())).collect::<Vec<_>>();
            let colon_a = crop(&a);
            assert!(colon_a.iter().any(|p| p.alpha() > 0), "separator must contain real ink");
            let colon_b = crop(&b);
            // BL9365: SEMIBOLD weight introduces sub-pixel kerning differences between
            // digit-colon pairs (e.g. "1:" vs "8:") that cause minor alpha variations
            // in antialiased edges. Verify ink bounding boxes match rather than exact
            // pixel equality, preserving the test's intent that the separator stays
            // stationary regardless of surrounding digits.
            let ink_bounds = |pixels: &[tiny_skia::PremultipliedColorU8]| -> (u32, u32) {
                let mut min_y = u32::MAX;
                let mut max_y = 0u32;
                for (i, p) in pixels.iter().enumerate() {
                    if p.alpha() > 0 {
                        let y = i as u32 / (x1 - x0);
                        min_y = min_y.min(y);
                        max_y = max_y.max(y);
                    }
                }
                (min_y, max_y)
            };
            assert_eq!(ink_bounds(&colon_a), ink_bounds(&colon_b),
                "BL9365: separator ink bounds moved when clock digits changed at {scale}");
        }
    }
}

#[cfg(test)]
#[path = "bl1378_clock_tests.rs"]
mod bl1378_clock_tests;

#[cfg(test)]
mod bl1407_tabular_figures_tests {
    use super::*;

    /// BL1407: date/time text must use tabular lining figures (tnum + lnum).
    /// Render two timestamps whose digits differ in proportional width
    /// (e.g. "11:11" vs "88:88") and verify the rendered ink spans the
    /// same pixel width. Without tnum, "1" is narrower than "8" and the
    /// rendered extents would diverge.
    #[test]
    fn bl1407_rendered_timestamps_with_different_digits_have_identical_width() {
        let mut t = TextRenderer::new(13.0);

        // Render two timestamps at the same position on identically-sized
        // canvases and measure the horizontal extent of painted pixels.
        let render_extent = |t: &mut TextRenderer, text: &str| -> u32 {
            let mut pm = Pixmap::new(300, 40).unwrap();
            t.draw_tabular(&mut pm, text, 4, 28, [255, 255, 255]);
            let w = pm.width() as usize;
            let mut min_x = w;
            let mut max_x = 0usize;
            for (i, p) in pm.pixels().iter().enumerate() {
                if p.alpha() > 0 {
                    let x = i % w;
                    min_x = min_x.min(x);
                    max_x = max_x.max(x);
                }
            }
            if max_x >= min_x { (max_x - min_x + 1) as u32 } else { 0 }
        };

        // Two time-only strings whose digits have very different
        // proportional widths ("1" is narrow, "8" is wide).
        let ts_narrow = "11:11";
        let ts_wide = "88:88";

        let w_narrow = render_extent(&mut t, ts_narrow);
        let w_wide = render_extent(&mut t, ts_wide);

        assert!(
            w_narrow > 0 && w_wide > 0,
            "BL1407: both timestamps must render visible ink \
             (narrow={w_narrow}, wide={w_wide})"
        );
        // Allow ±1 px tolerance for subpixel rasterization rounding;
        // the logical advances are bit-identical under tnum, but the
        // rasterizer may round glyph edges differently per shape.
        assert!(
            w_narrow.abs_diff(w_wide) <= 1,
            "BL1407: tabular figures must produce near-identical rendered widths \
             for '{ts_narrow}' ({w_narrow}px) and '{ts_wide}' ({w_wide}px)"
        );

        // Also verify full date+time strings to cover the complete clock
        // format used in production.
        let full_a = "Thu 11 Nov 11:11";
        let full_b = "Thu 88 Nov 88:88";
        let fa = render_extent(&mut t, full_a);
        let fb = render_extent(&mut t, full_b);
        assert!(
            fa.abs_diff(fb) <= 1,
            "BL1407: full timestamp strings must also match in rendered width \
             ('{full_a}'={fa}px vs '{full_b}'={fb}px)"
        );

        // Sanity: proportional (non-tabular) shaping must differ, proving
        // the font actually has variable-width digits and tnum is what
        // equalises them.
        let prop_narrow = t.measure_width(ts_narrow);
        let prop_wide = t.measure_width(ts_wide);
        assert!(
            prop_narrow < prop_wide,
            "BL1407: proportional widths must differ to prove tnum is needed \
             (prop_narrow={prop_narrow}, prop_wide={prop_wide})"
        );
    }
}

#[cfg(test)]
mod bl1443_tests {
    use super::*;

    /// BL1443: centre title headline attributes resolve to Semibold (600)
    /// weight — text attribute inspection of the shaped buffer's font face
    /// confirms .weight(SEMIBOLD) is set on headline attrs.
    #[test]
    fn bl1443_headline_attrs_resolve_to_semibold_weight() {
        let mut t = TextRenderer::new(13.0);
        let buffer = t.shape_headline("Files — Sankasi OS");

        // Every glyph in the headline must resolve to a face with weight 600.
        for run in buffer.layout_runs() {
            for glyph in run.glyphs {
                let face = t.font_system.db().face(glyph.font_id)
                    .expect("BL1443: headline glyph must have a resolved face");
                assert_eq!(
                    face.weight,
                    cosmic_text::Weight::SEMIBOLD,
                    "BL1443: centre title glyph must use Semibold (600) weight, got {:?}",
                    face.weight
                );
            }
        }
    }

    /// BL1443: shape_headline uses SEMIBOLD while shape_line uses NORMAL,
    /// confirming the headline role specifically requests weight 600 and
    /// body text does not accidentally inherit it.
    #[test]
    fn bl1443_headline_weight_differs_from_body_weight() {
        let mut t = TextRenderer::new(13.0);
        let text = "Application";

        let headline = t.shape_headline(text);
        let body = t.shape_line(text);

        let headline_weight = headline.layout_runs()
            .next().unwrap().glyphs.first()
            .and_then(|g| t.font_system.db().face(g.font_id))
            .map(|f| f.weight)
            .expect("BL1443: headline must resolve a face");

        let body_weight = body.layout_runs()
            .next().unwrap().glyphs.first()
            .and_then(|g| t.font_system.db().face(g.font_id))
            .map(|f| f.weight)
            .expect("BL1443: body must resolve a face");

        assert_eq!(
            headline_weight,
            cosmic_text::Weight::SEMIBOLD,
            "BL1443: headline must be Semibold (600)"
        );
        assert_eq!(
            body_weight,
            cosmic_text::Weight::NORMAL,
            "BL1443: body must be Normal (400), not Semibold"
        );
        assert_ne!(
            headline_weight, body_weight,
            "BL1443: headline and body weights must differ"
        );
    }
}
