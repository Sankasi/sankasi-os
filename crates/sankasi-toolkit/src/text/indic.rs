//! §11 Indic shaping, generalized by BL9791 (owner/toolkit-font-fallback) to
//! every script the bundled faces lack: static upright Noto faces preserve
//! conjuncts; no synthetic slant or tracking is applied. Runs the primary face
//! cannot render resolve per cluster through fontconfig (super::fallback) and
//! shape with HarfBuzz (rustybuzz) — Tamil, Arabic, CJK, emoji. Keep the
//! Latin-only fast path in the parent.
use super::*;
use super::fallback::{self, FallbackFace};
use unicode_script::{Script, UnicodeScript};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
enum IndicScript {
    Devanagari,
    Bengali,
    Gurmukhi,
    Gujarati,
    Oriya,
    Tamil,
    Telugu,
    Kannada,
    Malayalam,
    Sinhala,
}
impl IndicScript {
    fn name(self) -> &'static str {
        match self {
            Self::Devanagari => "devanagari",
            Self::Bengali => "bengali",
            Self::Gurmukhi => "gurmukhi",
            Self::Gujarati => "gujarati",
            Self::Oriya => "oriya",
            Self::Tamil => "tamil",
            Self::Telugu => "telugu",
            Self::Kannada => "kannada",
            Self::Malayalam => "malayalam",
            Self::Sinhala => "sinhala",
        }
    }
}
fn script(ch: char) -> Option<IndicScript> {
    if matches!(ch, '\u{0964}' | '\u{0965}') {
        return Some(IndicScript::Devanagari);
    }
    Some(match ch.script() {
        Script::Devanagari => IndicScript::Devanagari,
        Script::Bengali => IndicScript::Bengali,
        Script::Gurmukhi => IndicScript::Gurmukhi,
        Script::Gujarati => IndicScript::Gujarati,
        Script::Oriya => IndicScript::Oriya,
        Script::Tamil => IndicScript::Tamil,
        Script::Telugu => IndicScript::Telugu,
        Script::Kannada => IndicScript::Kannada,
        Script::Malayalam => IndicScript::Malayalam,
        Script::Sinhala => IndicScript::Sinhala,
        _ => return None,
    })
}
/// Whether the text needs the script layout: an Indic run, or a character the
/// primary face lacks that fontconfig resolves (BL9791) or a complex script
/// that must shape (Arabic, Hebrew, Thai, …).
pub(super) fn contains(font: &FontCache, text: &str) -> bool {
    !text.is_ascii() && text.chars().any(|c| {
        script(c).is_some()
            || (!font.has_primary_glyph(c) && !c.is_whitespace()
                && (complex_script(c) || fallback::fallback_for(c).is_some()))
    })
}

/// Scripts whose glyph forms join/reorder and must shape as a run, not per char.
fn complex_script(ch: char) -> bool {
    matches!(ch.script(),
        Script::Arabic | Script::Hebrew | Script::Thai | Script::Lao | Script::Khmer
        | Script::Myanmar | Script::Syriac | Script::Thaana | Script::Nko | Script::Adlam
        | Script::Mongolian | Script::Tibetan)
}
fn data(script: IndicScript, semibold: bool) -> &'static [u8] {
    macro_rules! faces {
        ($family:literal) => {
            if semibold {
                include_bytes!(concat!("../../fonts/indic/", $family, "-SemiBold.ttf"))
            } else {
                include_bytes!(concat!("../../fonts/indic/", $family, "-Regular.ttf"))
            }
        };
    }
    match script {
        IndicScript::Devanagari => faces!("NotoSansDevanagari"),
        IndicScript::Bengali => faces!("NotoSansBengali"),
        IndicScript::Gurmukhi => faces!("NotoSansGurmukhi"),
        IndicScript::Gujarati => faces!("NotoSansGujarati"),
        IndicScript::Oriya => include_bytes!("../../fonts/indic/NotoSansOriya-Regular.ttf"),
        IndicScript::Tamil => faces!("NotoSansTamil"),
        IndicScript::Telugu => faces!("NotoSansTelugu"),
        IndicScript::Kannada => faces!("NotoSansKannada"),
        IndicScript::Malayalam => faces!("NotoSansMalayalam"),
        IndicScript::Sinhala => faces!("NotoSansSinhala"),
    }
}
static FONTS: [OnceLock<Font>; 20] = [const { OnceLock::new() }; 20];
fn face(script: IndicScript, weight: u16) -> (&'static Font, &'static [u8]) {
    let semi = weight.min(650) >= 550 && script != IndicScript::Oriya;
    let bytes = data(script, semi);
    let font = FONTS[script as usize * 2 + usize::from(semi)].get_or_init(|| {
        Font::from_bytes(bytes, FontSettings::default()).expect("bundled upright Noto Indic face")
    });
    (font, bytes)
}
pub(super) fn renderable(ch: char) -> bool {
    script(ch).is_some_and(|script| face(script, 400).0.lookup_glyph_index(ch) != 0)
        || matches!(ch, '\u{200c}' | '\u{200d}')
        || fallback::fallback_for(ch).is_some_and(|f| f.font.lookup_glyph_index(ch) != 0)
}
fn factor(text: &str) -> f32 {
    let token = &sankasi_ui::theme::tokens()["type"]["indic"];
    text.chars()
        .filter_map(script)
        .map(|s| {
            token["per_script"][s.name()]
                .as_f64()
                .or_else(|| token["line_scale"].as_f64())
                .unwrap_or(1.18) as f32
        })
        .fold(1.0, f32::max)
}
#[derive(Clone)]
enum Source {
    Indic(IndicScript, u16),
    /// BL9791: a shaped glyph from the fontconfig-resolved fallback face.
    Fallback(&'static FallbackFace, u16),
    Latin(char),
    PrimaryGlyph(u16),
}

/// BL9791: the run kinds — a bundled Indic face, a fontconfig fallback face, or
/// the primary/CJK/symbol per-glyph path.
#[derive(Clone)]
enum RunKind {
    Indic(IndicScript),
    Fallback(&'static FallbackFace),
    Plain,
}
impl PartialEq for RunKind {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (RunKind::Indic(a), RunKind::Indic(b)) => a == b,
            (RunKind::Fallback(a), RunKind::Fallback(b)) => std::ptr::eq(*a, *b),
            (RunKind::Plain, RunKind::Plain) => true,
            _ => false,
        }
    }
}
impl RunKind {
    /// Whether this run's face covers a Common-script character (space,
    /// punctuation) that should stay with the run instead of splitting it.
    fn covers(&self, font: &FontCache, ch: char) -> bool {
        match self {
            RunKind::Indic(s) => face(*s, 400).0.lookup_glyph_index(ch) != 0,
            RunKind::Fallback(f) => f.font.lookup_glyph_index(ch) != 0,
            RunKind::Plain => font.has_primary_glyph(ch),
        }
    }
}
struct Glyph {
    source: Source,
    x: f32,
    y: f32,
}
struct Line {
    glyphs: Vec<Glyph>,
    width: f32,
}
pub(super) struct Layout {
    lines: Vec<Line>,
    pub metrics: TextMetrics,
    size: f32,
    weight: u16,
}
impl Layout {
    pub fn new(font: &FontCache, text: &str) -> Self {
        let shown = font.shown(text);
        let text = shown.as_ref();
        let min = sankasi_ui::theme::tokens()["type"]["indic"]["min_size"]
            .as_f64()
            .unwrap_or(13.0) as f32;
        let size = font.size_px.max(min);
        let ratio = size / font.size_px.max(1.0);
        let base_line = if font.role.is_some() {
            font.line_height_val
        } else {
            font.line_height_val
                .max(font.size_px * FontCache::BODY_LINE_HEIGHT / 13.0)
        };
        let line_height = base_line * ratio * factor(text);
        let weight = font.weight.min(650);
        let mut ascent = font.ascent * ratio;
        let mut descent = font.descent * ratio;
        for script in text.chars().filter_map(script) {
            if let Some(hm) = face(script, weight).0.horizontal_line_metrics(size) {
                ascent = ascent.max(hm.ascent);
                descent = descent.min(hm.descent);
            }
        }
        let mut lines = Vec::new();
        for line in text.split('\n') {
            let mut runs: Vec<(RunKind, String)> = Vec::new();
            for ch in line.chars() {
                // Inherited marks and joiners stay with their base, rather than
                // splitting a conjunct into separate shaping buffers.
                let previous = runs.last().map(|r| r.0.clone());
                let kind = if font.figure_index(ch).is_some() {
                    RunKind::Plain
                } else if let Some(s) = script(ch) {
                    RunKind::Indic(s)
                } else if ch.script() == Script::Inherited || matches!(ch, '\u{200c}' | '\u{200d}') {
                    previous.unwrap_or(RunKind::Plain)
                } else if ch.script() == Script::Common {
                    // Keep spaces/punctuation with the run when covered. A
                    // shared symbol the face lacks still uses primary/CJK fallback.
                    previous.filter(|k| k.covers(font, ch)).unwrap_or(RunKind::Plain)
                } else if !font.has_primary_glyph(ch) {
                    // BL9791: a character the primary lacks resolves per cluster
                    // through fontconfig and shapes with its fallback face.
                    match fallback::fallback_for(ch) {
                        Some(fb) => RunKind::Fallback(fb),
                        None => RunKind::Plain,
                    }
                } else {
                    RunKind::Plain
                };
                if let Some(last) = runs.last_mut().filter(|r| r.0 == kind) {
                    last.1.push(ch);
                } else {
                    runs.push((kind, ch.to_string()));
                }
            }
            let mut glyphs = Vec::new();
            let mut x = 0.0;
            for (kind, run) in runs {
                match kind {
                    RunKind::Indic(script) => {
                        let (_, bytes) = face(script, weight);
                        let face = rustybuzz::Face::from_slice(bytes, 0).expect("bundled Noto shaper");
                        let mut input = rustybuzz::UnicodeBuffer::new();
                        input.push_str(&run);
                        input.guess_segment_properties();
                        let shaped = rustybuzz::shape(&face, &[], input);
                        let units = size / face.units_per_em() as f32;
                        for (info, pos) in shaped.glyph_infos().iter().zip(shaped.glyph_positions()) {
                            glyphs.push(Glyph {
                                source: Source::Indic(script, info.glyph_id as u16),
                                x: x + pos.x_offset as f32 * units,
                                y: pos.y_offset as f32 * units,
                            });
                            x += pos.x_advance as f32 * units;
                        }
                    }
                    RunKind::Fallback(fb) => {
                        // BL9791: the fontconfig face shapes the run (HarfBuzz);
                        // its line metrics join the paragraph's ascent/descent.
                        if let Some(hm) = fb.font.horizontal_line_metrics(size) {
                            ascent = ascent.max(hm.ascent);
                            descent = descent.min(hm.descent);
                        }
                        for g in fallback::shape_run(fb.data(), &run, size) {
                            glyphs.push(Glyph {
                                source: Source::Fallback(fb, g.glyph_id),
                                x: x + g.x_offset,
                                y: g.y_offset,
                            });
                            x += g.x_advance;
                        }
                    }
                    RunKind::Plain => {
                        for ch in run.chars() {
                            let figure = font.figure_index(ch);
                            glyphs.push(Glyph {
                                source: figure.map_or(Source::Latin(ch), Source::PrimaryGlyph),
                                x,
                                y: 0.0,
                            });
                            x += if let Some(index) = figure {
                                font.font.metrics_indexed(index, size).advance_width
                            } else {
                                font.font_for(ch).metrics(ch, size).advance_width
                            };
                        }
                    }
                }
            }
            lines.push(Line { glyphs, width: x });
        }
        let width = lines.iter().map(|line| line.width).fold(0.0, f32::max);
        Self {
            lines,
            metrics: TextMetrics {
                width,
                ascent,
                descent,
                line_height,
                font_size: size,
            },
            size,
            weight,
        }
    }
    pub fn draw(
        &self,
        buf: &mut crate::render::Renderer,
        font: &FontCache,
        x: i32,
        baseline: i32,
        color: [u8; 3],
        opacity: f32,
    ) -> i32 {
        let scale = buf.scale_f();
        let opacity = if opacity.is_finite() {
            opacity.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let mut pending = Vec::new();
        if opacity > 0.0 {
            for (row, line) in self.lines.iter().enumerate() {
                for glyph in &line.glyphs {
                    let size = self.size * scale;
                    let (metrics, alpha) = match glyph.source {
                        Source::Indic(script, index) => {
                            face(script, self.weight).0.rasterize_indexed(index, size)
                        }
                        Source::Fallback(fb, index) => fb.font.rasterize_indexed(index, size),
                        Source::Latin(ch) => font.font_for(ch).rasterize(ch, size),
                        Source::PrimaryGlyph(index) => font.font.rasterize_indexed(index, size),
                    };
                    if alpha.is_empty() {
                        continue;
                    }
                    let px = (x as f32 * scale + glyph.x * scale).round() as i32 + metrics.xmin;
                    let py = ((baseline as f32 + row as f32 * self.metrics.line_height - glyph.y)
                        * scale)
                        .round() as i32
                        - metrics.ymin
                        - metrics.height as i32;
                    if opacity == 1.0 {
                        buf.blit_glyph_px(
                            px,
                            py,
                            metrics.width as u32,
                            metrics.height as u32,
                            &alpha,
                            color,
                        );
                    } else {
                        pending.push((px, py, GlyphBitmap { metrics, alpha }));
                    }
                }
            }
        }
        // Preserve the shared renderer's complete-label opacity: overlapping
        // conjunct glyphs must not accumulate extra disabled-state ink.
        if !pending.is_empty() {
            let (w, h) = buf.size_px();
            let x0 = pending
                .iter()
                .map(|g| g.0)
                .min()
                .unwrap()
                .clamp(0, w as i32) as usize;
            let y0 = pending
                .iter()
                .map(|g| g.1)
                .min()
                .unwrap()
                .clamp(0, h as i32) as usize;
            let x1 = pending
                .iter()
                .map(|g| g.0 + g.2.metrics.width as i32)
                .max()
                .unwrap()
                .clamp(0, w as i32) as usize;
            let y1 = pending
                .iter()
                .map(|g| g.1 + g.2.metrics.height as i32)
                .max()
                .unwrap()
                .clamp(0, h as i32) as usize;
            let before: Vec<u32> = (y0..y1)
                .flat_map(|y| {
                    buf.pixels()[y * w as usize + x0..y * w as usize + x1]
                        .iter()
                        .copied()
                })
                .collect();
            for (x, y, g) in pending {
                buf.blit_glyph_px(
                    x,
                    y,
                    g.metrics.width as u32,
                    g.metrics.height as u32,
                    &g.alpha,
                    color,
                );
            }
            for y in y0..y1 {
                for x in x0..x1 {
                    let at = y * w as usize + x;
                    let original = before[(y - y0) * (x1 - x0) + x - x0];
                    let painted = buf.pixels()[at];
                    let channel = |shift: u32| {
                        let a = ((original >> shift) & 255) as f32;
                        let b = ((painted >> shift) & 255) as f32;
                        (a + (b - a) * opacity).round() as u32
                    };
                    buf.pixels_mut()[at] = (channel(16) << 16) | (channel(8) << 8) | channel(0);
                }
            }
        }
        x + self.lines.last().map(|l| l.width).unwrap_or(0.0).round() as i32
    }
}

#[cfg(test)]
mod tests;
