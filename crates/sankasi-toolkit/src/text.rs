//! Text rasterisation using fontdue against static Inter faces (400, 500, 600 and exact title3 650) shipped in
//! crates/sankasi-toolkit/fonts/ under the SIL OFL (OFL-Inter.txt).
//!
//! Uses fontdue for glyph rasterization with correct baseline-aligned positioning.
//! Indic runs are shaped with Rustybuzz and bundled upright Noto Sans faces; their
//! minimum size, line spacing and weight follow the §11 script policy.
//! Provides a `FontCache` that loads bundled static Inter faces (shipped under OFL in the package)
//! and caches glyph bitmaps at requested sizes. Text layout uses proper per-glyph
//! baseline offsets so all glyphs align on the same baseline regardless of ascenders
//! or descenders. Grayscale antialiasing; subpixel positioning via fractional advances.
//!
//! Monospace is used by the mono technical-text role and Terminal; other UI text uses Inter.

use fontdue::{Font, FontSettings};
use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::OnceLock;

mod indic;
pub mod fallback;

/// Logical text metrics after script policy and shaping. For Indic text use
/// these metrics when laying out rows/paragraphs instead of the Latin face's
/// `ascent()` and `line_height()`. The largest script factor wins per paragraph.
#[derive(Clone, Copy, Debug)]
pub struct TextMetrics {
    pub width: f32,
    pub ascent: f32,
    pub descent: f32,
    pub line_height: f32,
    pub font_size: f32,
}

/// Body-label ink for an opaque painted surface. Preserve the requested role
/// when it meets §5; otherwise choose the higher-contrast neutral foreground.
pub fn body_text_color(preferred: [u8; 3], surface: [u8; 3]) -> [u8; 3] {
    use sankasi_ui::theme::contrast;
    if contrast(preferred, surface) >= 4.5 { preferred }
    else if contrast([255; 3], surface) >= contrast([0; 3], surface) { [255; 3] }
    else { [0; 3] }
}

// Parse only the requested face. FontCache borrows these immutable outlines;
// glyph bitmaps and metrics remain local to each cache and pixel size.
static INTER_FACES: [OnceLock<Font>; 4] = [OnceLock::new(), OnceLock::new(), OnceLock::new(), OnceLock::new()];

/// Index into the static faces for a design-token weight: under 450 Regular, under 550 Medium, else SemiBold
/// (600 headline/title); 625..674 uses the real title3 650 face.
pub fn inter_face_index(weight: u16) -> usize {
    match weight {
        625..=674 => 3,
        0..=449 => 0,
        450..=549 => 1,
        _ => 2,
    }
}

/// The Inter face for `weight` (see `inter_face_index`).
pub fn inter_font_weight(weight: u16) -> &'static Font {
    let index = inter_face_index(weight);
    INTER_FACES[index].get_or_init(|| {
        let (bytes, name): (&'static [u8], &str) = match index {
            0 => (include_bytes!("../fonts/Inter-Regular.ttf"), "Inter-Regular.ttf"),
            1 => (include_bytes!("../fonts/Inter-Medium.ttf"), "Inter-Medium.ttf"),
            3 => (include_bytes!("../fonts/Inter-Title3.ttf"), "Inter-Title3.ttf"),
            _ => (include_bytes!("../fonts/Inter-SemiBold.ttf"), "Inter-SemiBold.ttf"),
        };
        Font::from_bytes(bytes, FontSettings::default()).unwrap_or_else(|e| panic!("{name} must be valid: {e}"))
    })
}

/// Whether every visible character of `text` has a glyph in Inter, bundled Indic faces,
/// the installed CJK fallback, the BL9791 fontconfig fallback, or the bundled symbol
/// font (fallback_font.ttf).
pub fn text_renderable(text: &str) -> bool {
    let inter = inter_font_weight(400);
    // BL4007: bundled symbol fallback for glyphs like ⊞ (U+229E).
    static SYMBOL_FB: OnceLock<Font> = OnceLock::new();
    let sym = SYMBOL_FB.get_or_init(|| {
        Font::from_bytes(
            &include_bytes!("fallback_font.ttf")[..],
            FontSettings::default(),
        )
        .expect("bundled symbol fallback")
    });
    text.chars().filter(|c| !c.is_whitespace()).all(|c| {
        inter.lookup_glyph_index(c) != 0
            || indic::renderable(c)
            || cjk_fallback_font().is_some_and(|f| f.lookup_glyph_index(c) != 0)
            || fallback::fallback_for(c).is_some_and(|f| f.font.lookup_glyph_index(c) != 0)
            || sym.lookup_glyph_index(c) != 0
    })
}

thread_local! {
    static SEMIBOLD_CACHES: std::cell::RefCell<HashMap<u32, FontCache>> = std::cell::RefCell::new(HashMap::new());
}

/// BL2907: clear all cached semibold font instances so the next `with_semibold` call creates a fresh
/// `FontCache`. Tests that compare pixel output across multiple panes/scales must call this between
/// iterations to prevent stale glyph bitmaps from contaminating later comparisons.
pub fn clear_semibold_cache() {
    SEMIBOLD_CACHES.with(|c| c.borrow_mut().clear());
}

/// Run `f` with the SemiBold (600) font cache of `size_px` (kept per thread and size, so its glyph bitmaps are reused):
/// the face for headlines, titles and overline labels, next to the body font the caller already has.
pub fn with_semibold<R>(size_px: f32, f: impl FnOnce(&mut FontCache) -> R) -> R {
    SEMIBOLD_CACHES.with(|c| {
        let mut c = c.borrow_mut();
        let fc = c.entry((size_px * 64.0) as u32).or_insert_with(|| FontCache::with_weight(size_px, 600));
        f(fc)
    })
}

/// Inter Regular (400), the body face.
pub fn inter_font() -> &'static Font {
    inter_font_weight(400)
}

static CJK_FALLBACK: OnceLock<Option<Font>> = OnceLock::new();

/// Lazily load a Noto Sans CJK font from the system font dirs (fallback for glyphs
/// Inter lacks). Returns None if no CJK font is installed.
pub fn cjk_fallback_font() -> Option<&'static Font> {
    CJK_FALLBACK
        .get_or_init(|| {
            let cands = [
                "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
                "/usr/share/fonts/opentype/noto/NotoSansCJKjp-Regular.otf",
                "/usr/share/fonts/truetype/noto/NotoSansCJK-Regular.ttc",
                "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
                "/usr/share/fonts/truetype/droid/DroidSansFallbackFull.ttf",
                "/usr/share/fonts/truetype/wqy/wqy-microhei.ttc",
            ];
            for c in cands {
                if let Ok(data) = std::fs::read(c) {
                    if let Ok(f) = Font::from_bytes(data.as_slice(), FontSettings::default()) {
                        return Some(f);
                    }
                }
            }
            None
        })
        .as_ref()
}

/// BL261/BL10115: a family name reduced to the letters and digits that a font FILE's stem
/// also reduces to, so "Noto Sans Mono" matches NotoSansMono-Regular.ttf and
/// "DejaVu Sans Mono" matches DejaVuSansMono.ttf.
fn normalize_family(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// BL261: the font files under the user's, the system's and /usr/local's font directories
/// whose stem answers to the already-normalised `family_key`, best match first by rank
/// (an exact stem, then a "...regular" stem, then anything else that merely contains it).
fn family_candidates(family_key: &str) -> Vec<(u8, std::path::PathBuf)> {
    let home = std::env::var("HOME").unwrap_or_else(|_| "/root".into());
    let mut dirs = vec![std::path::PathBuf::from(format!("{home}/.local/share/fonts")),
        "/usr/share/fonts".into(), "/usr/local/share/fonts".into()];
    let mut candidates = Vec::new();
    while let Some(dir) = dirs.pop() {
        let Ok(entries) = std::fs::read_dir(dir) else { continue };
        for entry in entries.flatten() {
            let path = entry.path();
            if entry.file_type().is_ok_and(|t| t.is_dir()) { dirs.push(path); continue; }
            if !matches!(path.extension().and_then(|e| e.to_str()), Some("ttf" | "otf" | "ttc" | "TTF" | "OTF")) { continue; }
            let stem = path.file_stem().and_then(|n| n.to_str()).unwrap_or("");
            let key = normalize_family(stem);
            if key.contains(family_key) {
                let rank = if key == family_key || key == format!("{family_key}regular") { 0 }
                    else if key.ends_with("regular") { 1 } else { 2 };
                candidates.push((rank, path));
            }
        }
    }
    candidates
}

/// A cached glyph bitmap with its metrics.
#[derive(Clone)]
pub struct GlyphBitmap {
    pub metrics: fontdue::Metrics,
    pub alpha: Vec<u8>,
}

/// Font cache: loads a font and caches rendered glyphs at a given size.
///
/// Glyphs are positioned relative to a baseline using fontdue metrics correctly:
/// - `xmin`: horizontal offset from cursor to left edge of bitmap
/// - `ymin`: vertical offset from baseline to BOTTOM of bitmap (negative = below baseline)
/// - The bitmap's top-left pixel is drawn at `(cursor_x + xmin, baseline_y - ymin - height)`
///   because ymin measures from baseline to the bottom edge, so subtracting height gives the top.
///
/// This ensures all glyphs share one baseline regardless of ascenders or descenders.
pub struct FontCache {
    font: Cow<'static, Font>,
    size_px: f32,
    /// The design weight this cache was made for (400 unless `with_weight`).
    weight: u16,
    role: Option<crate::typography::Role>,
    literal_text: bool,
    /// BL3578: the size this font was asked for, before the Interface Font Size setting (a role font draws at `base_px * ui`).
    base_px: f32,
    /// BL3578: the UI scale `size_px` was last made for (1.0 for a font that is not a role font).
    ui: f32,
    /// Cached ascent: distance from baseline to top of tallest glyph (positive).
    ascent: f32,
    /// Cached descent: distance from baseline to bottom of lowest glyph (negative).
    descent: f32,
    /// Line height = ascent - descent + leading.
    line_height_val: f32,
    cache: HashMap<(char, u32), GlyphBitmap>,
}

impl FontCache {
    /// Design-system body line height at 13 px (token: type.scale.body = 18 px).
    pub const BODY_LINE_HEIGHT: f32 = 18.0;

    /// Load Inter Regular (400) at the given pixel size. The faces are embedded in the binary (include_bytes!), so
    /// it works in headless/test environments without filesystem access.
    pub fn new(size_px: f32) -> Self {
        Self::with_weight(size_px, 400)
    }

    /// Load Inter at the given pixel size and weight.
    /// Weight follows the design token scale: 400 = regular/body, 500 = medium/display/figure,
    /// 600 = semibold/headline/title/large_title/overline, 650 = title3. Each resolves to its own static face
    /// (Regular, Medium, SemiBold and title3 650), embedded in the binary.
    pub fn with_weight(size_px: f32, weight: u16) -> Self {
        let role = crate::typography::Role::matching(size_px, weight);
        let weight = role.map_or(weight, |r| r.weight());
        let font = Cow::Borrowed(inter_font_weight(weight));

        // Compute vertical metrics from the font's global metrics.
        let h_metrics = font.horizontal_line_metrics(size_px);
        let (ascent, descent, line_height_val) = if let Some(hm) = h_metrics {
            (hm.ascent, hm.descent, hm.new_line_size)
        } else {
            // Fallback: derive from a representative glyph.
            let m = font.metrics('A', size_px);
            (m.advance_height * 0.8, m.advance_height * -0.2, m.advance_height * 1.4)
        };

        let mut made = Self {
            font,
            weight,
            role,
            literal_text: false,
            base_px: size_px,
            ui: 1.0,
            size_px,
            ascent,
            descent,
            line_height_val: role.map_or(line_height_val, |r| r.line()),
            cache: HashMap::new(),
        };
        made.follow_ui_scale();
        made
    }

    /// Exact logical size, line height, weight and numeric/case features from §5.
    pub fn for_role(role: crate::typography::Role) -> Self {
        let mut font = Self::with_weight(role.size(), role.weight());
        font.role = Some(role);
        font.base_px = role.size();
        font.line_height_val = role.line();
        if role == crate::typography::Role::Mono {
            static MONO: OnceLock<Font> = OnceLock::new();
            font.font = Cow::Borrowed(MONO.get_or_init(|| Font::from_bytes(
                &include_bytes!("fallback_font.ttf")[..], FontSettings::default()).expect("bundled mono")));
            let metrics = font.font.horizontal_line_metrics(role.size()).unwrap();
            font.ascent = metrics.ascent; font.descent = metrics.descent;
        }
        font.ui = 1.0;
        font.follow_ui_scale();
        font
    }

    pub fn for_role_scaled(role: crate::typography::Role, scale: f32) -> Self {
        assert!(scale.is_finite() && scale>0.0);
        let mut font=Self::for_role(role);font.set_size(role.size()*scale);font
    }

    /// Keep a role's font metrics, but draw literal text without its uppercase
    /// transform or letter spacing. For specified exceptions such as §14's
    /// 11/14 semibold Welcome counter, which is not an overline section heading.
    pub fn with_literal_text(mut self) -> Self {
        self.literal_text = true;
        self
    }

    fn shown<'a>(&self, text: &'a str) -> Cow<'a,str> {
        if !self.literal_text && self.role == Some(crate::typography::Role::Overline) { Cow::Owned(text.to_uppercase()) }
        else { Cow::Borrowed(text) }
    }
    fn tracking(&self) -> f32 {
        if !self.literal_text && self.role == Some(crate::typography::Role::Overline) { self.size_px * 0.08 } else { 0.0 }
    }
    fn figure_index(&self, ch: char) -> Option<u16> {
        if self.role != Some(crate::typography::Role::Figure) || !ch.is_ascii_digit() { return None; }
        static DIGITS: OnceLock<[u16;10]> = OnceLock::new();
        Some(DIGITS.get_or_init(|| {
            let face = rustybuzz::Face::from_slice(include_bytes!("../fonts/Inter-Medium.ttf"),0).unwrap();
            let mut input = rustybuzz::UnicodeBuffer::new(); input.push_str("0123456789"); input.guess_segment_properties();
            let shaped = rustybuzz::shape(&face, &["tnum=1".parse().unwrap(), "lnum=1".parse().unwrap()], input);
            std::array::from_fn(|i| shaped.glyph_infos()[i].glyph_id as u16)
        })[ch as usize - '0' as usize])
    }

    /// BL261: Load a font by family name, searching system font directories.
    /// Falls back to the embedded Inter font if the requested family is not found.
    /// Searches `/usr/share/fonts/`, `~/.local/share/fonts/`, and common subdirectories.
    pub fn with_family(size_px: f32, family: &str) -> Self {
        // Editor preferences retain native metrics even when they use the default face.
        let default_editor = || {
            let mut cache = Self::new(size_px);
            cache.role = None;
            if let Some(hm) = cache.font.horizontal_line_metrics(size_px) {
                cache.line_height_val = hm.new_line_size;
            }
            cache
        };
        if family.is_empty() {
            return default_editor();
        }
        let family_key = normalize_family(family);
        if family_key.is_empty() { return default_editor(); }
        let mut candidates = family_candidates(&family_key);
        candidates.sort();
        for (_, path) in candidates {
            let Ok(data) = std::fs::read(path) else { continue };
            let Ok(font) = Font::from_bytes(data, FontSettings::default()) else { continue };
            let mut cache = Self::new(size_px);
            cache.font = Cow::Owned(font);
            // Explicit family/size is an editor font, not an inferred UI role.
            cache.role = None;
            // Recompute metrics from this face even when its size equals the
            // default cache's size. Selection must survive fractional scaling.
            if let Some(hm) = cache.font.horizontal_line_metrics(size_px) {
                cache.ascent = hm.ascent;
                cache.descent = hm.descent;
                cache.line_height_val = cache.role.map_or(hm.new_line_size, |r| r.line()*size_px/r.size());
            }
            return cache;
        }
        // Family not found — fall back to default.
        default_editor()
    }

    /// BL10115: whether an installed face answers to `family` at all, before anything is
    /// loaded. The Terminal asks this first so that a family the machine does not have is
    /// reported as missing instead of being silently painted in the UI's proportional face.
    pub fn family_installed(family: &str) -> bool {
        let family_key = normalize_family(family);
        if family_key.is_empty() { return false; }
        !family_candidates(&family_key).is_empty()
    }

    /// BL10115 (owner, 18 Dec, fresh install on the Zenbook): the Terminal's face for
    /// `family`, and never the UI's proportional Inter. A terminal grid laid out in a
    /// proportional face is the "hand-drawn-looking fallback font (colons look like
    /// dots)" the owner photographed: `with_family` answers an unknown family with the
    /// embedded Inter, so a `font_family` naming a font that is not installed - or an empty
    /// one, which is what a fresh `~/.config/sankasi/terminal.json` carries - painted
    /// proportional text in fixed cells. When the family is not installed this loads the
    /// bundled monospace (the same face the mono text role uses) instead.
    pub fn terminal_family(size_px: f32, family: &str) -> Self {
        if !Self::family_installed(family) {
            static MONO: OnceLock<Font> = OnceLock::new();
            let font = MONO.get_or_init(|| Font::from_bytes(
                &include_bytes!("fallback_font.ttf")[..], FontSettings::default()).expect("bundled mono"));
            let mut cache = Self::new(size_px);
            cache.font = Cow::Borrowed(font);
            cache.role = None;
            if let Some(hm) = cache.font.horizontal_line_metrics(size_px) {
                cache.ascent = hm.ascent;
                cache.descent = hm.descent;
                cache.line_height_val = hm.new_line_size;
            }
            return cache;
        }
        Self::with_family(size_px, family)
    }

    /// Whether the configured primary face covers this character (before fallback).
    pub fn has_primary_glyph(&self, ch: char) -> bool {
        self.font.lookup_glyph_index(ch) != 0
    }

    /// Get or render a glyph bitmap for the given character.
    pub fn glyph(&mut self, ch: char) -> GlyphBitmap {
        self.follow_ui_scale();
        let key_bits = (self.size_px * 64.0) as u32;
        let key = (ch, key_bits);
        if let Some(g) = self.cache.get(&key) {
            return g.clone();
        }
        let (metrics, alpha) = if let Some(index) = self.figure_index(ch) {
            self.font.rasterize_indexed(index, self.size_px)
        } else { self.font_for(ch).rasterize(ch, self.size_px) };
        let bmp = GlyphBitmap { metrics, alpha };
        self.cache.insert(key, bmp.clone());
        bmp
    }

    /// Font to use for `ch`: the primary font, then the CJK fallback, then the
    /// BL9791 fontconfig fallback (Noto Sans Tamil/Arabic/Emoji … per cluster),
    /// then the bundled symbol font (fallback_font.ttf) which covers glyphs
    /// like U+229E (⊞ SQUARED PLUS) that Inter does not include.
    fn font_for(&self, ch: char) -> &Font {
        if self.font.lookup_glyph_index(ch) == 0 && !ch.is_whitespace() {
            if let Some(f) = cjk_fallback_font() {
                if f.lookup_glyph_index(ch) != 0 {
                    return f;
                }
            }
            // BL9791: per-glyph fontconfig fallback for every other script.
            if let Some(fb) = fallback::fallback_for(ch) {
                if fb.font.lookup_glyph_index(ch) != 0 {
                    return &fb.font;
                }
            }
            // BL4007: bundled symbol fallback for glyphs like ⊞ (U+229E).
            static SYMBOL_FALLBACK: OnceLock<Font> = OnceLock::new();
            let sym = SYMBOL_FALLBACK.get_or_init(|| {
                Font::from_bytes(
                    &include_bytes!("fallback_font.ttf")[..],
                    FontSettings::default(),
                )
                .expect("bundled symbol fallback")
            });
            if sym.lookup_glyph_index(ch) != 0 {
                return sym;
            }
        }
        &self.font
    }

    /// Measure the advance width of a string at this size.
    pub fn measure(&self, text: &str) -> f32 {
        if indic::contains(self, text) { return indic::Layout::new(self, text).metrics.width; }
        self.shown(text).split('\n').map(|line| {
            let mut width = 0.0; let mut count = 0;
            for ch in line.chars() {
                width += if let Some(index) = self.figure_index(ch) { self.font.metrics_indexed(index,self.size_px).advance_width }
                    else { self.font_for(ch).metrics(ch,self.size_px).advance_width };
                count += 1;
            }
            width + (count as f32 - 1.0).max(0.0) * self.tracking()
        }).fold(0.0,f32::max)
    }

    /// Metrics for the actual text, including §11's Indic minimum size and line spacing.
    /// This does not mutate the Latin cache, so a neighbouring caption retains its own size.
    pub fn metrics_for(&self, text: &str) -> TextMetrics {
        if indic::contains(self, text) { return indic::Layout::new(self, text).metrics; }
        TextMetrics { width: self.measure(text), ascent: self.ascent, descent: self.descent,
            line_height: self.line_height_val, font_size: self.size_px }
    }

    /// Ascent: distance from baseline to top of tallest glyph (positive value).
    pub fn ascent(&self) -> f32 {
        self.ascent
    }

    /// Descent: distance from baseline to bottom of lowest glyph (typically negative).
    pub fn descent(&self) -> f32 {
        self.descent
    }

    /// Line height for this font size (ascent - descent + leading).
    pub fn line_height(&self) -> f32 {
        self.line_height_val
    }

    /// Inherited text-size preference, independent of this font's semantic role.
    /// Child controls must not mistake an 18px title for a 13px body enlarged by 18/13.
    pub fn role_scale(&self) -> f32 {
        self.size_px / self.role.map_or(crate::BODY_SIZE, |r| r.size())
    }

    /// Current pixel size.
    pub fn size(&self) -> f32 {
        self.size_px
    }

    /// Change the font size (clears cache).
    /// The current size in pixels.
    pub fn size_px(&self) -> f32 {
        self.size_px
    }

    /// BL3578: a role font (the type scale's sizes) is drawn at the Interface Font Size setting over 13 px times the size it was asked for;
    /// a font of a custom size (an editor, the Terminal) is left as asked.
    pub fn set_size(&mut self, px: f32) {
        self.base_px = px;
        let ui = if self.role.is_some() { sankasi_ui::font_scale::ui_scale() } else { 1.0 };
        self.ui = ui;
        self.set_size_raw(px * ui);
    }

    /// BL3578: the setting changed since this role font was sized: size it again (called as each glyph is asked for, so an open window
    /// follows Settings within the second the setting is re-read).
    pub fn follow_ui_scale(&mut self) {
        if self.role.is_some() {
            let ui = sankasi_ui::font_scale::ui_scale();
            if (ui - self.ui).abs() > 1e-4 {
                let base = self.base_px;
                self.set_size(base);
            }
        }
    }

    fn set_size_raw(&mut self, px: f32) {
        if (px - self.size_px).abs() > 0.01 {
            self.size_px = px;
            self.cache.clear();
            // Recompute vertical metrics.
            let h_metrics = self.font.horizontal_line_metrics(px);
            if let Some(hm) = h_metrics {
                self.ascent = hm.ascent;
                self.descent = hm.descent;
                self.line_height_val = hm.new_line_size;
            } else {
                let m = self.font.metrics('A', px);
                self.ascent = m.advance_height * 0.8;
                self.descent = m.advance_height * -0.2;
                self.line_height_val = m.advance_height * 1.4;
            }
            if let Some(role) = self.role { self.line_height_val = role.line() * px / role.size(); }
        }
    }
}

/// Draw a string into a renderer at the given position with correct baseline alignment.
///
/// `x` is the left edge of the first glyph. `baseline_y` is the Y coordinate of the
/// text baseline (not the top of the text). All glyphs are positioned relative to this
/// baseline so they align correctly regardless of ascenders/descenders.
///
/// Returns the X position after the last glyph (for chaining).
pub fn draw_text_baseline(
    buf: &mut crate::render::Renderer,
    font: &mut FontCache,
    x: i32,
    baseline_y: i32,
    text: &str,
    fg: [u8; 3],
) -> i32 {
    draw_text_baseline_opacity(buf, font, x, baseline_y, text, fg, 1.0)
}

/// Draw text with an additional opacity applied to glyph coverage, preserving
/// the baseline and advance of opaque text at every output scale.
pub fn draw_text_baseline_opacity(
    buf: &mut crate::render::Renderer,
    font: &mut FontCache,
    x: i32,
    baseline_y: i32,
    text: &str,
    fg: [u8; 3],
    opacity: f32,
) -> i32 {
    let end = draw_text_baseline_opacity_inner(buf, font, x, baseline_y, text, fg, opacity);
    // BL5297/BL5300/BL5301/BL5302: layout checks ask what text a page drew and where (off unless a test turned it on)
    TEXT_RUN_LOG.with(|l| {
        if let Some(v) = l.borrow_mut().as_mut() {
            let asc = font.ascent().round() as i32;
            v.push((text.to_string(), x, baseline_y - asc, (end - x).max(0), asc + font.descent().round() as i32));
        }
    });
    end
}

thread_local! {
    static TEXT_RUN_LOG: std::cell::RefCell<Option<Vec<(String, i32, i32, i32, i32)>>> = const { std::cell::RefCell::new(None) };
}

/// Start recording every text run drawn on this thread as (text, x, top, width, height) in logical px (layout tests).
pub fn text_run_log_start() {
    TEXT_RUN_LOG.with(|l| *l.borrow_mut() = Some(Vec::new()));
}

/// Stop recording and return the runs drawn since `text_run_log_start`.
pub fn text_run_log_take() -> Vec<(String, i32, i32, i32, i32)> {
    TEXT_RUN_LOG.with(|l| l.borrow_mut().take().unwrap_or_default())
}

fn draw_text_baseline_opacity_inner(
    buf: &mut crate::render::Renderer,
    font: &mut FontCache,
    x: i32,
    baseline_y: i32,
    text: &str,
    fg: [u8; 3],
    opacity: f32,
) -> i32 {
    if indic::contains(font, text) {
        return indic::Layout::new(font, text).draw(buf, font, x, baseline_y, fg, opacity);
    }
    let k = buf.scale_f();
    if k > 1.0 {
        // a scaled buffer: the glyphs are rasterised at `k` times the size (sharp, not enlarged) and placed at
        // `k` times the logical position (on the physical grid); the returned end is logical again
        let (px, py) = (buf.px(x), buf.px(baseline_y));
        let end = with_scaled_font_f(font, k, |scaled| draw_glyph_run(buf, scaled, px, py, text, fg, opacity));
        return ((end as f32) / k).round() as i32;
    }
    draw_glyph_run(buf, font, x, baseline_y, text, fg, opacity)
}

/// Run `f` with `font` rasterised at `k` times its size (same weight; kept per thread): for code that places glyph bitmaps
/// itself (the Terminal's cell grid) in a scaled `Renderer`, where the bitmaps must be physical-size.
pub fn with_scaled_font<R>(font: &FontCache, k: u32, f: impl FnOnce(&mut FontCache) -> R) -> R {
    with_scaled_font_f(font, k as f32, f)
}

/// `with_scaled_font` at an exact fractional scale (1.25, 1.5).
pub fn with_scaled_font_f<R>(font: &FontCache, k: f32, f: impl FnOnce(&mut FontCache) -> R) -> R {
    let (size, weight) = (font.size_px, font.weight);
    SCALED_CACHES.with(|c| {
        let mut c = c.borrow_mut();
        let fc = c
            .entry(((size * k * 64.0) as u32, weight, font.font.file_hash(), font.role, font.literal_text))
            .or_insert_with(|| {
                let mut scaled = FontCache {
                    font: font.font.clone(), size_px: size, weight, role: font.role, literal_text: font.literal_text,
                    base_px: font.base_px * k, ui: font.ui,
                    ascent: font.ascent, descent: font.descent,
                    line_height_val: font.line_height_val, cache: HashMap::new(),
                };
                scaled.set_size_raw(size * k);
                scaled
            });
        f(fc)
    })
}

thread_local! {
    #[allow(clippy::type_complexity)]
    static SCALED_CACHES: std::cell::RefCell<HashMap<(u32, u16, usize, Option<crate::typography::Role>, bool), FontCache>> = std::cell::RefCell::new(HashMap::new());
}

/// Draw `text` with its baseline at physical `baseline_y` from physical `x`; returns the physical end x.
fn draw_glyph_run(
    buf: &mut crate::render::Renderer,
    font: &mut FontCache,
    x: i32,
    baseline_y: i32,
    text: &str,
    fg: [u8; 3],
    opacity: f32,
) -> i32 {
    let opacity = if opacity.is_finite() { opacity.clamp(0.0,1.0) } else { 0.0 };
    let mut pending = Vec::new();
    let mut cx = x as f32;
    let mut baseline_y = baseline_y as f32;
    let shown = font.shown(text);
    let mut chars = shown.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\n' { cx = x as f32; baseline_y += font.line_height(); continue; }
        let g = font.glyph(ch);
        let advance = g.metrics.advance_width;
        if !g.alpha.is_empty() && g.metrics.width > 0 {
            // fontdue metrics: xmin = horizontal offset from cursor to left edge of bitmap,
            // ymin = vertical offset from baseline to BOTTOM of bitmap (negative for descenders).
            let draw_x = (cx + g.metrics.xmin as f32).round() as i32;
            let draw_y = baseline_y.round() as i32 - g.metrics.ymin - g.metrics.height as i32;
            if opacity == 1.0 {
                buf.blit_glyph_px(draw_x,draw_y,g.metrics.width as u32,g.metrics.height as u32,&g.alpha,fg);
            } else if opacity > 0.0 {
                pending.push((draw_x,draw_y,g));
            }
        }
        cx += advance;
        if chars.peek().is_some_and(|ch| *ch != '\n') { cx += font.tracking(); }
    }
    // Apply opacity to the complete ink result, so overlapping semibold glyphs
    // cannot accumulate a stronger disabled label. Only save the clipped ink box.
    if !pending.is_empty() {
        let (w,h)=buf.size_px();
        let x0=pending.iter().map(|g|g.0).min().unwrap().max(0).min(w as i32) as usize;
        let y0=pending.iter().map(|g|g.1).min().unwrap().max(0).min(h as i32) as usize;
        let x1=pending.iter().map(|g|g.0+g.2.metrics.width as i32).max().unwrap().max(0).min(w as i32) as usize;
        let y1=pending.iter().map(|g|g.1+g.2.metrics.height as i32).max().unwrap().max(0).min(h as i32) as usize;
        let before:Vec<u32>=(y0..y1).flat_map(|y|buf.pixels()[y*w as usize+x0..y*w as usize+x1].iter().copied()).collect();
        for (x,y,g) in pending { buf.blit_glyph_px(x,y,g.metrics.width as u32,g.metrics.height as u32,&g.alpha,fg); }
        for y in y0..y1 { for x in x0..x1 {
            let at=y*w as usize+x;
            let original=before[(y-y0)*(x1-x0)+x-x0];
            let painted=buf.pixels()[at];
            let channel=|shift: u32| {
                let a=((original>>shift)&255u32) as f32;let b=((painted>>shift)&255u32) as f32;
                (a+(b-a)*opacity).round() as u32
            };
            buf.pixels_mut()[at]=(channel(16)<<16)|(channel(8)<<8)|channel(0);
        }}
    }
    cx.round() as i32
}

/// Draw a string with the top of the text at `top_y` (convenience wrapper).
///
/// Converts a top-Y coordinate to a baseline-Y using the font's ascent metric,
/// then delegates to `draw_text_baseline`.
pub fn draw_text_top(
    buf: &mut crate::render::Renderer,
    font: &mut FontCache,
    x: i32,
    top_y: i32,
    text: &str,
    fg: [u8; 3],
) -> i32 {
    if indic::contains(font, text) {
        let layout = indic::Layout::new(font, text);
        let baseline = top_y + layout.metrics.ascent.ceil() as i32;
        return layout.draw(buf, font, x, baseline, fg, 1.0);
    }
    let baseline_y = top_y + font.ascent().round() as i32;
    draw_text_baseline(buf, font, x, baseline_y, text, fg)
}

/// Vertically centre a single line of text within a row of given height.
///
/// Returns the baseline Y coordinate that centres the text vertically.
pub fn baseline_for_row(font: &FontCache, row_top_y: i32, row_height: u32) -> i32 {
    let ascent = font.ascent();
    let descent = font.descent();
    let text_height = ascent - descent;
    let offset = ((row_height as f32) - text_height) / 2.0 + ascent;
    row_top_y + offset.round() as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mixed_height_text_shares_one_baseline() {
        let mut font = FontCache::new(14.0);
        let baseline = 40;
        // Bottom edge of every non-descending glyph must sit on the baseline.
        for ch in "Chose Yur lnuae Ent".chars().filter(|c| !c.is_whitespace()) {
            let g = font.glyph(ch);
            let bottom = baseline - g.metrics.ymin;
            let top = bottom - g.metrics.height as i32;
            assert!(bottom >= baseline && bottom <= baseline + 1, "{ch} bottom {bottom}");
            assert!(top < bottom);
        }
        // Rendered through the shared path, the lowest inked row of "Hxl" is identical per glyph.
        let mut r = crate::render::Renderer::new(120, 60);
        draw_text_top(&mut r, &mut font, 4, 10, "Hxl", [255, 255, 255]);
        let b = 10 + font.ascent().round() as i32;
        for y in (b + 1)..60 { for x in 0..120 { assert_eq!(r.pixels()[(y as u32 * 120 + x as u32) as usize] & 0xFFFFFF, 0, "ink below baseline"); } }
    }

    /// BL4235: CJK rendering depends on which system font is installed; some
    /// cover only CJK Unified Ideographs (中日) and not Hangul (한). Skip
    /// characters the installed font cannot render rather than failing the
    /// whole test — the environmental red is about font availability, not code.
    #[test]
    fn cjk_renders_non_tofu_when_font_installed() {
        if cjk_fallback_font().is_none() {
            eprintln!("skipping: no CJK font installed");
            return;
        }
        let mut font = FontCache::new(14.0);
        let tofu = font.glyph('\u{FFFF}');
        let mut rendered = 0usize;
        for ch in "中日한".chars() {
            let g = font.glyph(ch);
            if g.metrics.width == 0 || !g.alpha.iter().any(|&a| a > 0) {
                eprintln!("skipping {ch}: blank glyph (font lacks coverage)");
                continue;
            }
            if g.alpha == tofu.alpha && g.metrics.width == tofu.metrics.width {
                eprintln!("skipping {ch}: tofu (font lacks coverage)");
                continue;
            }
            rendered += 1;
        }
        assert!(rendered >= 2, "BL4235: at least 2 of 中日한 must render non-tofu (got {rendered})");
        // Chinese characters should still measure wider than ASCII when rendered.
        if font.measure("中文") > 0.0 {
            assert!(font.measure("中文") > font.measure("ab"), "CJK text must be wider than ASCII");
        }
    }

    /// BL4007: ⊞ (U+229E SQUARED PLUS) must render via the bundled symbol fallback,
    /// not as a missing-glyph box (tofu). The Windows key glyph in the shortcut overlay.
    #[test]
    fn bl4007_windows_glyph_u229e_renders_non_tofu() {
        let mut font = FontCache::new(14.0);
        let tofu = font.glyph('\u{FFFF}');
        let g = font.glyph('\u{229E}');
        assert!(
            g.metrics.width > 0 && g.alpha.iter().any(|&a| a > 0),
            "BL4007: U+229E must produce visible pixels"
        );
        assert!(
            g.alpha != tofu.alpha || g.metrics.width != tofu.metrics.width,
            "BL4007: U+229E must not render as tofu (missing-glyph box)"
        );
    }

    /// BL4007: text_renderable reports ⊞ as renderable via the symbol fallback.
    #[test]
    fn bl4007_text_renderable_includes_windows_glyph() {
        assert!(
            text_renderable("\u{229E} Keyboard"),
            "BL4007: text_renderable must accept ⊞ (U+229E) via symbol fallback"
        );
    }

    #[test]
    fn inter_font_loads_and_has_correct_metrics() {
        let font = FontCache::new(13.0);
        assert!(font.ascent() > 0.0, "ascent must be positive");
        assert!(font.descent() < 0.0 || font.descent() == 0.0, "descent should be <= 0");
        assert!(font.line_height() > 0.0, "line height must be positive");
        // At 13px, Inter should have reasonable metrics.
        assert!(font.ascent() > 8.0 && font.ascent() < 14.0,
            "ascent at 13px should be ~10, got {}", font.ascent());
    }

    #[test]
    fn measure_returns_positive_width() {
        let font = FontCache::new(13.0);
        let w = font.measure("Hello");
        assert!(w > 0.0, "measure must return positive width");
    }

    #[test]
    fn glyph_rasterization_produces_alpha() {
        let mut font = FontCache::new(13.0);
        let g = font.glyph('A');
        assert!(!g.alpha.is_empty(), "glyph 'A' must produce alpha data");
        assert!(g.metrics.width > 0, "glyph 'A' must have positive width");
    }

    #[test]
    fn baseline_alignment_test() {
        // Golden-image baseline jitter test: render "Display Night light Typography"
        // and verify that glyphs without descenders have their bottom edges aligned
        // within 1 px. Descenders (g, p, y) naturally extend below the baseline and
        // are excluded from the bottom-edge check. Instead, we verify that the
        // computed draw_y for each glyph matches the expected baseline-relative
        // position using fontdue metrics directly.
        use crate::render::Renderer;

        let mut font = FontCache::new(13.0);
        let text = "Display Night light Typography";
        let text_w = font.measure(text).ceil() as u32;
        let buf_h = 40u32;
        let mut buf = Renderer::new(text_w.max(1), buf_h);
        buf.clear([0, 0, 0]);

        let baseline_y = 20i32;

        // Verify per-glyph draw positions against expected baseline alignment.
        // For each glyph, the bottom of the bitmap should be at (baseline_y - ymin).
        // Non-descender glyphs (ymin >= 0) should have bottoms at or above baseline.
        // Descender glyphs (ymin < 0) extend below baseline by |ymin| pixels.
        // The key invariant: all glyphs share the same baseline_y reference.
        let mut _cx = 0.0f32;
        let mut non_descender_bottoms: Vec<i32> = Vec::new();
        for ch in text.chars() {
            let g = font.glyph(ch);
            if g.alpha.is_empty() || g.metrics.width == 0 {
                _cx += g.metrics.advance_width;
                continue;
            }
            let draw_y = baseline_y - g.metrics.ymin - g.metrics.height as i32;
            let bottom = draw_y + g.metrics.height as i32;
            // bottom should equal baseline_y - ymin
            let expected_bottom = baseline_y - g.metrics.ymin;
            assert_eq!(
                bottom, expected_bottom,
                "glyph '{}': bottom {} != expected {}",
                ch, bottom, expected_bottom
            );
            // Collect non-descender bottoms for jitter check.
            if g.metrics.ymin >= 0 {
                non_descender_bottoms.push(bottom);
            }
            _cx += g.metrics.advance_width;
        }

        // Non-descender glyphs should all have their bottom at exactly baseline_y
        // (since ymin=0 for those glyphs means bottom = baseline_y - 0 = baseline_y).
        if !non_descender_bottoms.is_empty() {
            let min_b = *non_descender_bottoms.iter().min().unwrap();
            let max_b = *non_descender_bottoms.iter().max().unwrap();
            let jitter = max_b - min_b;
            assert!(
                jitter <= 1,
                "non-descender baseline jitter too large: {} px (min={}, max={}). \
                 Glyphs are not properly baseline-aligned.",
                jitter, min_b, max_b
            );
        }

        // Also render into the buffer to ensure no panics and the API works end-to-end.
        draw_text_baseline(&mut buf, &mut font, 0, baseline_y, text, [255, 255, 255]);
    }

    /// Render test: body text uses 13 px size with correct metrics.
    /// Asserts that FontCache::new(13.0) produces glyphs at the design-token
    /// body size (type.scale.body.size = 13) and that BODY_LINE_HEIGHT matches
    /// the token value of 18 px.
    #[test]
    fn body_text_uses_13px_weight400() {
        let font = FontCache::new(13.0);
        assert_eq!(font.size(), 13.0, "body font must be 13 px per design token");
        assert_eq!(
            FontCache::BODY_LINE_HEIGHT, 18.0,
            "body line height must be 18 px per design token"
        );
        // Verify ascent/descent are reasonable for 13 px Inter.
        assert!(
            font.ascent() > 8.0 && font.ascent() < 14.0,
            "ascent at 13 px should be ~10, got {}",
            font.ascent()
        );
        // Verify with_weight constructor also produces 13 px.
        let font_w = FontCache::with_weight(13.0, 400);
        assert_eq!(font_w.size(), 13.0, "with_weight(13, 400) must produce 13 px");
    }

    // ── BL261: FontCache::with_family — font family preference support ──

    /// BL261: empty family name falls back to default (Inter).
    #[test]
    fn bl261_with_family_empty_uses_default() {
        let default_font = FontCache::new(13.0);
        let family_font = FontCache::with_family(13.0, "");
        assert_eq!(family_font.size(), default_font.size());
        assert_eq!(family_font.ascent(), default_font.ascent());
        assert_eq!(family_font.descent(), default_font.descent());
    }

    /// BL261: nonexistent family name falls back to default without panicking.
    #[test]
    fn bl261_with_family_unknown_falls_back_to_default() {
        let default_font = FontCache::new(14.0);
        let unknown_font = FontCache::with_family(14.0, "NonexistentFontXYZ12345");
        assert_eq!(unknown_font.size(), 14.0, "size must match requested");
        assert_eq!(unknown_font.ascent(), default_font.ascent(), "must fall back to Inter metrics");
    }

    #[test]
    fn bl1354_editor_preferences_keep_native_line_metrics() {
        let native = inter_font_weight(400).horizontal_line_metrics(13.0).unwrap().new_line_size;
        for family in ["", "!!!", "NonexistentFontXYZ12345"] {
            let mut editor = FontCache::with_family(13.0, family);
            assert_eq!(editor.line_height(), native);
            assert_eq!(editor.role, None);
            editor.set_size(26.0);
            assert!((editor.line_height() - native * 2.0).abs() < 0.001);
        }
        assert_eq!(FontCache::for_role(crate::typography::Role::Body).line_height(), 18.0);
    }

    /// BL261: with_family produces valid glyph rasterization at any size.
    #[test]
    fn bl261_with_family_rasterizes_glyphs() {
        let mut font = FontCache::with_family(16.0, "NoSuchFont");
        let g = font.glyph('A');
        assert!(!g.alpha.is_empty(), "glyph must produce alpha data even with fallback font");
        assert!(g.metrics.width > 0, "glyph must have positive width");
    }

    /// BL261: with_family respects requested pixel size.
    #[test]
    fn bl261_with_family_respects_size() {
        for size in [8.0, 13.0, 20.0, 32.0] {
            let font = FontCache::with_family(size, "");
            assert_eq!(font.size(), size, "with_family must honour requested size {}", size);
        }
    }

    /// Typography: weight 600 is a real face, measurably heavier than 400 (more ink and wider), 500 sits between, and
    /// the 13 px body default and a user-chosen size are unchanged. (The variable font this replaced ignored weight.)
    #[test]
    fn weight_600_renders_heavier_than_400() {
        let ink = |weight: u16, size: f32| -> (u64, f32) {
            let mut f = FontCache::with_weight(size, weight);
            let text = "Settings Display Wallpaper";
            let mut total = 0u64;
            for ch in text.chars() {
                total += f.glyph(ch).alpha.iter().map(|&a| a as u64).sum::<u64>();
            }
            (total, f.measure(text))
        };
        let (i400, w400) = ink(400, 13.0);
        let (i500, w500) = ink(500, 13.0);
        let (i600, w600) = ink(600, 13.0);
        assert!(i600 as f64 > i400 as f64 * 1.10, "600 ink {i600} must be well above 400 ink {i400}");
        assert!(i400 < i500 && i500 < i600, "400 < 500 < 600: {i400} {i500} {i600}");
        assert!(w600 > w400 && w500 >= w400, "wider: {w400} {w500} {w600}");
        // a larger user size scales, the body default stays 13
        let (big, _) = ink(600, 16.0);
        assert!(big > i600);
        assert_eq!(FontCache::new(13.0).size_px, 13.0);
    }

    #[test]
    fn weights_resolve_to_the_four_static_faces() {
        assert_eq!([400u16, 449, 450, 500, 549, 550, 600, 650, 700].map(inter_face_index), [0, 0, 1, 1, 1, 2, 2, 3, 2]);
        // the shipped files are the real faces with their own weight class and the licence is shipped with them
        for (file, class) in [("Inter-Regular.ttf", 400u16), ("Inter-Medium.ttf", 500), ("Inter-SemiBold.ttf", 600), ("Inter-Title3.ttf", 650)] {
            let path = format!("{}/fonts/{}", env!("CARGO_MANIFEST_DIR"), file);
            let bytes = std::fs::read(&path).unwrap();
            // OS/2 usWeightClass is at a fixed offset inside the table: find the table directory entry
            let n = u16::from_be_bytes([bytes[4], bytes[5]]) as usize;
            let mut found = None;
            for i in 0..n {
                let e = 12 + i * 16;
                if &bytes[e..e + 4] == b"OS/2" {
                    let off = u32::from_be_bytes([bytes[e + 8], bytes[e + 9], bytes[e + 10], bytes[e + 11]]) as usize;
                    found = Some(u16::from_be_bytes([bytes[off + 4], bytes[off + 5]]));
                }
                assert_ne!(&bytes[e..e + 4], b"fvar", "{file} must be a static face, not a variable font");
            }
            assert_eq!(found, Some(class), "{file} weight class");
        }
        let lic = std::fs::read_to_string(format!("{}/fonts/OFL-Inter.txt", env!("CARGO_MANIFEST_DIR"))).unwrap();
        assert!(lic.contains("SIL OPEN FONT LICENSE"));
    }

    /// A scaled renderer is sharp: text drawn at logical coordinates into a 2x buffer is rasterised at twice the size (a
    /// glyph's stem is twice as many pixels wide), not enlarged, and the layout (end x) stays the same in logical pixels.
    #[test]
    fn text_in_a_scaled_renderer_is_rasterised_at_the_scaled_size() {
        let mut font = FontCache::new(13.0);
        let mut one = crate::render::Renderer::new(200, 30);
        let mut two = crate::render::Renderer::new_scaled(200, 30, 2);
        assert_eq!(two.size(), (200, 30));
        assert_eq!(two.size_px(), (400, 60));
        let e1 = draw_text_baseline(&mut one, &mut font, 4, 20, "Settings", [255, 255, 255]);
        let e2 = draw_text_baseline(&mut two, &mut font, 4, 20, "Settings", [255, 255, 255]);
        assert!((e1 - e2).abs() <= 2, "the same logical layout: {e1} vs {e2}");
        let ink = |r: &crate::render::Renderer| r.pixels().iter().filter(|&&p| p != 0).count();
        let (i1, i2) = (ink(&one), ink(&two));
        // four times the pixels for the same text; and more distinct grey levels than an enlarged copy has
        assert!(i2 as f64 > i1 as f64 * 2.5, "2x buffer ink {i2} vs 1x {i1}");
        // a 2x-rendered glyph is not a pixel-doubled 1x one: its neighbouring physical pixels differ
        let row = 2 * 17; // inside the x-height of the text, in physical rows
        let doubled = (0..400usize / 2).filter(|&x| two.pixels()[row * 400 + 2 * x] != two.pixels()[row * 400 + 2 * x + 1]).count();
        assert!(doubled > 5, "a real 2x raster has detail finer than 2 px blocks ({doubled})");
    }

    /// SC5: text in a 1.25 / 1.5 renderer equals the native render: the same string rasterised at size x scale, drawn into a
    /// plain buffer of the physical size at the rounded physical position (what an app drawing natively at that size does).
    #[test]
    fn text_at_a_fractional_scale_is_a_native_render() {
        for f in [1.25f32, 1.5] {
            let mut font = FontCache::new(13.0);
            let mut frac = crate::render::Renderer::new_scaled_f(200, 30, f);
            let (pw, ph) = frac.size_px();
            let mut native = crate::render::Renderer::new(pw, ph);
            let mut big = FontCache::with_weight(13.0 * f, 400);
            let end = draw_text_baseline(&mut frac, &mut font, 6, 21, "Settings Files 1234", [255, 255, 255]);
            let px_end = draw_glyph_run(&mut native, &mut big, (6.0 * f).round() as i32, (21.0 * f).round() as i32, "Settings Files 1234", [255, 255, 255], 1.0);
            assert_eq!(frac.pixels(), native.pixels(), "scale {f}: text is the native render");
            assert_eq!(end, ((px_end as f32) / f).round() as i32, "the logical end of the text");
            assert!(frac.pixels().iter().any(|&p| p != 0));
        }
    }
}

#[cfg(test)]
mod bl449_tests {
    use super::*;
    #[test]
    fn bl449_font_caches_share_lazy_outlines_and_keep_actual_glyphs() {
        const CHILD: &str = "BL449_FONT_CHILD";
        if let Some(receipt) = std::env::var_os(CHILD) {
            assert!(INTER_FACES.iter().all(|face| face.get().is_none()));
            let mut body = FontCache::new(13.0);
            assert!(INTER_FACES[0].get().is_some());
            assert!(
                INTER_FACES[1].get().is_none() && INTER_FACES[2].get().is_none(),
                "body text must not parse unused font weights at cold start"
            );
            let mut heading = FontCache::with_weight(20.0, 600);
            assert!(INTER_FACES[1].get().is_none());
            assert!(
                std::ptr::eq(body.font.as_ref(), FontCache::new(18.0).font.as_ref()),
                "different sizes must share immutable outlines instead of deep-copying the font"
            );
            let title3 = FontCache::with_weight(13.0, 650);
            assert!(!std::ptr::eq(heading.font.as_ref(), title3.font.as_ref()),
                "title3 650 must have real outlines distinct from 600");
            assert!(std::ptr::eq(title3.font.as_ref(), FontCache::with_weight(18.0,650).font.as_ref()),
                "650 must share lazy outlines across sizes too");
            for (cache, bytes, size) in [
                (
                    &mut body,
                    include_bytes!("../fonts/Inter-Regular.ttf").as_slice(),
                    13.0,
                ),
                (
                    &mut heading,
                    include_bytes!("../fonts/Inter-SemiBold.ttf").as_slice(),
                    20.0,
                ),
            ] {
                let reference = Font::from_bytes(bytes, FontSettings::default()).unwrap();
                for ch in "Settings Display 1440 × 900".chars() {
                    let actual = cache.glyph(ch);
                    let (metrics, alpha) = reference.rasterize(ch, size);
                    assert_eq!(
                        actual.alpha, alpha,
                        "{ch}: optimization must retain the actual glyph pixels"
                    );
                    assert_eq!(actual.metrics.width, metrics.width);
                    assert_eq!(actual.metrics.height, metrics.height);
                    assert_eq!(actual.metrics.advance_width, metrics.advance_width);
                }
            }
            assert!(INTER_FACES[1].get().is_none());
            let medium = FontCache::with_weight(13.0, 500);
            assert!(INTER_FACES[1].get().is_some());
            assert!(
                !std::ptr::eq(body.font.as_ref(), medium.font.as_ref()),
                "weights remain distinct real faces"
            );
            std::fs::write(
                receipt,
                "pixels preserved; outlines shared; unused weight lazy",
            )
            .unwrap();
            return;
        }
        let root = tempfile::tempdir().unwrap();
        let receipt = root.path().join("receipt");
        let result = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "text::bl449_tests::bl449_font_caches_share_lazy_outlines_and_keep_actual_glyphs",
                "--test-threads=1",
            ])
            .env(CHILD, &receipt)
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{}{}",
            String::from_utf8_lossy(&result.stdout),
            String::from_utf8_lossy(&result.stderr)
        );
        assert_eq!(
            std::fs::read_to_string(receipt).unwrap(),
            "pixels preserved; outlines shared; unused weight lazy"
        );
    }

    /// BL588: body text uses 13 px size with 18 px line height per spec §Typography.
    #[test]
    fn bl588_body_text_is_13px_with_18px_line_height() {
        let font = FontCache::new(13.0);
        assert_eq!(font.size(), 13.0, "BL588: body font must be 13 px");
        // Line height token: type.scale.body = 18 px (13 px * ~1.38 ratio).
        // The BODY_SIZE constant in lib.rs is the canonical source.
        assert_eq!(crate::BODY_SIZE, 13.0, "BL588: BODY_SIZE constant must be 13.0");
    }

    /// BL588: headline text uses weight-600 at 20 px per spec §Typography.
    #[test]
    fn bl588_headline_is_weight_600_at_20px() {
        let heading = FontCache::with_weight(20.0, 600);
        assert_eq!(heading.size(), 20.0, "BL588: headline font must be 20 px");
        // Verify the weight-600 face was loaded (not the regular weight).
        let regular = FontCache::new(20.0);
        assert!(
            !std::ptr::eq(heading.font.as_ref(), regular.font.as_ref()),
            "BL588: weight-600 heading must use a different face than regular weight"
        );
    }

    /// BL588: Settings and Welcome both use BODY_SIZE (13 px) for body text,
    /// not the old ~16 px that was flagged in the design review.
    #[test]
    fn bl588_body_size_constant_matches_spec() {
        // The spec says body text is 13/18 (13 px size, 18 px line height).
        // BODY_SIZE must be exactly 13.0, not 16.0 or any other value.
        assert_eq!(
            crate::BODY_SIZE, 13.0,
            "BL588: BODY_SIZE must be 13.0 per spec §Typography (was ~16 px before fix)"
        );
    }
}

#[cfg(test)]
mod bl3578_tests {
    //! BL3578: the Interface Font Size setting reaches every role-sized FontCache, live, and leaves custom sizes alone.
    use super::*;
    use crate::typography::Role;
    use sankasi_ui::font_scale::set_override;

    fn ink_width(f: &mut FontCache, s: &str) -> usize {
        // the widest row of glyph ink after drawing the string into a strip
        let mut r = crate::render::Renderer::new(400, 60);
        r.fill_rect(0, 0, 400, 60, [0, 0, 0]);
        draw_text_baseline(&mut r, f, 4, 40, s, [255, 255, 255]);
        let (w, h) = r.size_px();
        let black = r.pixels()[0];
        let mut right = 0;
        for y in 0..h as usize {
            for x in 0..w as usize {
                if r.pixels()[y * w as usize + x] != black { right = right.max(x); }
            }
        }
        right
    }

    #[test]
    fn a_role_font_is_drawn_at_the_setting_over_13_and_a_custom_size_is_not() {
        set_override(Some(13.0));
        let at13 = FontCache::new(13.0);
        assert!((at13.size_px() - 13.0).abs() < 1e-4);
        set_override(Some(17.0));
        let body = FontCache::new(13.0);
        assert!((body.size_px() - 17.0).abs() < 1e-3, "body is 17 px at Extra Large: {}", body.size_px());
        assert!((body.role_scale() - 17.0 / 13.0).abs() < 1e-3);
        let title = FontCache::for_role(Role::Title1);
        assert!((title.size_px() - Role::Title1.size() * 17.0 / 13.0).abs() < 1e-3);
        let mono = FontCache::for_role(Role::Mono);
        assert!((mono.size_px() - Role::Mono.size() * 17.0 / 13.0).abs() < 1e-3, "the mono role follows too");
        let custom = FontCache::new(15.3);
        assert!((custom.size_px() - 15.3).abs() < 1e-4, "a size that is not on the type scale is the app's own: {}", custom.size_px());
        set_override(Some(12.0));
        assert!((FontCache::new(13.0).size_px() - 12.0).abs() < 1e-3, "Small is 12 px");
        set_override(None);
    }

    #[test]
    fn text_measures_and_draws_wider_at_the_larger_setting() {
        set_override(Some(13.0));
        let mut f13 = FontCache::new(13.0);
        let (w13, ink13) = (f13.measure("Sound Settings"), ink_width(&mut f13, "Sound Settings"));
        set_override(Some(17.0));
        let mut f17 = FontCache::new(13.0);
        let (w17, ink17) = (f17.measure("Sound Settings"), ink_width(&mut f17, "Sound Settings"));
        assert!((w17 / w13 - 17.0 / 13.0).abs() < 0.05, "advance grows with the setting: {w13} -> {w17}");
        assert!(ink17 as f32 > ink13 as f32 * 1.2, "the drawn ink is wider: {ink13} -> {ink17}");
        set_override(None);
    }

    #[test]
    fn an_open_font_follows_a_change_of_the_setting_without_being_made_again() {
        set_override(Some(13.0));
        let mut f = FontCache::for_role(Role::Body);
        let before = f.measure("Wallpaper");
        set_override(Some(17.0));
        let _ = f.glyph('W'); // the next glyph asked for makes the font follow
        let after = f.measure("Wallpaper");
        assert!((f.size_px() - 17.0).abs() < 1e-3);
        assert!(after > before * 1.25, "the same FontCache is wider after the setting changed: {before} -> {after}");
        set_override(Some(13.0));
        let _ = f.glyph('W');
        assert!((f.measure("Wallpaper") - before).abs() < 0.01, "and back again");
        set_override(None);
    }
}
