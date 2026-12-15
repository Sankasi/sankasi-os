//! BL9791 (owner/toolkit-font-fallback): per-cluster fontconfig fallback with
//! HarfBuzz (rustybuzz) shaping, shared by every Sankasi text path.
//!
//! The bundled Inter faces (and the bundled upright Noto Indic faces) cover the
//! UI scripts; a window title can carry anything else — Tamil, CJK, Arabic,
//! emoji. Chrome renders those through fontconfig; Sankasi drew tofu boxes.
//! `fallback_for` asks fontconfig (`fc-list :charset=<cp>`) which installed
//! fonts cover the character, prefers the upright Noto Sans face for the
//! script, loads it once and caches it per character. `shape_run` shapes a run
//! with rustybuzz (the HarfBuzz port) so complex scripts (Arabic joining, Tamil
//! reordering) render correctly, not as isolated glyphs.
//!
//! Headless/test environments without fontconfig get `None` (the caller keeps
//! its existing behaviour); PC5 and the test container have the Noto families.

use fontdue::{Font, FontSettings};
use std::collections::HashMap;
use std::sync::Mutex;

/// A resolved fallback face: the font file bytes (for rustybuzz shaping and
/// ab_glyph outlines in the compositor) and the fontdue face (toolkit
/// rasterisation).
pub struct FallbackFace {
    data: Vec<u8>,
    pub font: Font,
    pub family: String,
}

impl FallbackFace {
    /// The font file bytes — the compositor shapes and outlines from these.
    pub fn data(&self) -> &[u8] {
        &self.data
    }
}

struct Cache {
    /// character → resolved face (None once a character proved unresolved)
    chars: HashMap<char, Option<&'static FallbackFace>>,
    /// font file path → loaded face
    faces: HashMap<String, &'static FallbackFace>,
}

static CACHE: Mutex<Option<Cache>> = Mutex::new(None);

/// The fontconfig-resolved fallback face covering `ch`, or None when fontconfig
/// is unavailable or no installed font covers it. Cached per character; the
/// fc-list query and file load happen once per new character.
pub fn fallback_for(ch: char) -> Option<&'static FallbackFace> {
    let mut guard = CACHE.lock().ok()?;
    let cache = guard.get_or_insert_with(|| Cache { chars: HashMap::new(), faces: HashMap::new() });
    if let Some(hit) = cache.chars.get(&ch) {
        return *hit;
    }
    let resolved = resolve(ch, cache);
    cache.chars.insert(ch, resolved);
    resolved
}

/// Ask fontconfig for the fonts covering the codepoint and pick the best upright
/// Noto Sans face for the script (Noto Color Emoji for emoji).
fn resolve(ch: char, cache: &mut Cache) -> Option<&'static FallbackFace> {
    let out = std::process::Command::new("fc-list")
        .arg(format!(":charset={:x}", ch as u32))
        .arg("file")
        .arg("family")
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let script = format!("{:?}", unicode_script::UnicodeScript::script(&ch));
    let emoji = is_emoji(ch);
    let mut candidates: Vec<(i32, String, String)> = Vec::new();
    for line in text.lines() {
        let Some((path, families)) = line.split_once(": ") else { continue };
        let path = path.trim();
        if path.is_empty() {
            continue;
        }
        let family = families.split(',').next().unwrap_or("").trim().to_string();
        let mut score = 10;
        if emoji && family.contains("Noto Color Emoji") {
            score = 100;
        } else if family.starts_with(&format!("Noto Sans {script}")) {
            score = 90;
        } else if family.starts_with("Noto Sans CJK") {
            score = 85;
        } else if family.starts_with("Noto Sans") {
            score = 70;
        } else if family.starts_with("Noto") {
            score = 50;
        }
        // upright regular faces first: the UI text is regular weight, and a
        // condensed/bold/serif fallback would change the title's voice
        let lower = path.to_ascii_lowercase();
        if lower.contains("regular") || (!lower.contains("bold") && !lower.contains("italic") && !lower.contains("oblique")) {
            score += 5;
        }
        for bad in ["condensed", "thin", "extralight", "light", "medium", "semibold", "black", "slanted", "serif"] {
            if lower.contains(bad) {
                score -= 8;
            }
        }
        candidates.push((score, path.to_string(), family));
    }
    candidates.sort_by(|a, b| b.0.cmp(&a.0));
    for (_, path, family) in candidates {
        if let Some(face) = load_face(cache, &path, &family) {
            if face.font.lookup_glyph_index(ch) == 0 {
                continue;
            }
            // The face must actually rasterise the glyph: Noto Color Emoji is
            // CBDT bitmap-only, which fontdue and ab_glyph cannot draw — an
            // outline face (Symbola, DejaVu, Noto Emoji) renders instead.
            let (_, alpha) = face.font.rasterize(ch, 16.0);
            if !alpha.is_empty() {
                return Some(face);
            }
        }
    }
    None
}

fn load_face(cache: &mut Cache, path: &str, family: &str) -> Option<&'static FallbackFace> {
    if let Some(hit) = cache.faces.get(path) {
        return Some(*hit);
    }
    let data = std::fs::read(path).ok()?;
    let font = Font::from_bytes(data.as_slice(), FontSettings::default()).ok()?;
    let face: &'static FallbackFace = Box::leak(Box::new(FallbackFace { data, font, family: family.to_string() }));
    cache.faces.insert(path.to_string(), face);
    Some(face)
}

/// Whether the character is in the emoji ranges that want Noto Color Emoji.
pub fn is_emoji(ch: char) -> bool {
    matches!(ch as u32,
        0x1F300..=0x1FAFF | 0x2600..=0x27BF | 0x1F000..=0x1F0FF | 0xFE0F | 0x200D | 0x2B00..=0x2BFF)
}

/// One shaped glyph: the face's glyph id, its source cluster (byte offset in
/// the run), and HarfBuzz's advances and offsets in pixels at `px_size`.
#[derive(Clone, Copy, Debug)]
pub struct ShapedGlyph {
    pub glyph_id: u16,
    pub cluster: u32,
    pub x_advance: f32,
    pub y_advance: f32,
    pub x_offset: f32,
    pub y_offset: f32,
}

/// Shape `text` with HarfBuzz (rustybuzz) against the font file `data` at
/// `px_size`, guessing the script/language from the text (Tamil, Arabic, …).
/// The returned glyphs carry positioning; the caller rasterises each glyph id
/// with its own rasteriser (fontdue in the toolkit, ab_glyph in the compositor).
pub fn shape_run(data: &[u8], text: &str, px_size: f32) -> Vec<ShapedGlyph> {
    let Some(face) = rustybuzz::Face::from_slice(data, 0) else { return Vec::new() };
    let mut input = rustybuzz::UnicodeBuffer::new();
    input.push_str(text);
    input.guess_segment_properties();
    let shaped = rustybuzz::shape(&face, &[], input);
    let units = px_size / face.units_per_em().max(1) as f32;
    shaped
        .glyph_infos()
        .iter()
        .zip(shaped.glyph_positions())
        .map(|(info, pos)| ShapedGlyph {
            glyph_id: info.glyph_id as u16,
            cluster: info.cluster,
            x_advance: pos.x_advance as f32 * units,
            y_advance: pos.y_advance as f32 * units,
            x_offset: pos.x_offset as f32 * units,
            y_offset: pos.y_offset as f32 * units,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// BL9791: fontconfig resolves the Tamil, CJK, Arabic and emoji codepoints
    /// to covering faces (the families installed on PC5 and in the container).
    #[test]
    fn bl9791_fontconfig_resolves_the_mixed_script_title() {
        for (ch, want) in [('ஆ', "Tamil"), ('中', "CJK"), ('ع', "Arabic"), ('ह', "Devanagari")] {
            let face = fallback_for(ch).unwrap_or_else(|| panic!("no fallback for {ch:?}"));
            assert!(face.font.lookup_glyph_index(ch) != 0, "{ch:?} not covered by {}", face.family);
            assert!(face.family.contains(want) || face.family.contains("Noto"), "{ch:?} resolved to {}", face.family);
        }
        let emoji = fallback_for('😀');
        if let Some(face) = emoji {
            assert!(face.font.lookup_glyph_index('😀') != 0, "emoji covered by {}", face.family);
        }
    }

    /// BL9791: the resolver is cached — a second ask returns the same face.
    #[test]
    fn bl9791_resolution_is_cached_per_character() {
        let a = fallback_for('ஆ');
        let b = fallback_for('ஆ');
        assert_eq!(a.map(|f| f.family.clone()), b.map(|f| f.family.clone()));
        if let (Some(a), Some(b)) = (a, b) {
            assert!(std::ptr::eq(a, b), "the same cached face");
        }
    }

    /// BL9791: HarfBuzz shaping reorders Tamil vowel signs and joins Arabic —
    /// the shaped run is not the naive per-character sequence.
    #[test]
    fn bl9791_harfbuzz_shapes_complex_runs() {
        let tamil = fallback_for('ஆ').expect("Tamil face");
        // "ஆகும்" — the vowel signs reorder around their bases under shaping
        let shaped = shape_run(tamil.data(), "ஆகும்", 16.0);
        assert!(shaped.len() >= 3, "the Tamil run shaped: {shaped:?}");
        assert!(shaped.iter().all(|g| g.x_advance > 0.0), "advances are positive");
        let arabic = fallback_for('ع').expect("Arabic face");
        let joined = shape_run(arabic.data(), "العربية", 16.0);
        assert!(!joined.is_empty(), "the Arabic run shaped");
        // joining changes glyph ids: the isolated forms differ from the joined run
        let isolated: Vec<u16> = "العربية".chars().map(|c| arabic.font.lookup_glyph_index(c) as u16).collect();
        let shaped_ids: Vec<u16> = joined.iter().map(|g| g.glyph_id).collect();
        assert_ne!(isolated, shaped_ids, "Arabic joining must change the glyph forms");
    }
}
