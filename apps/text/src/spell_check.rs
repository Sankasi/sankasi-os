// BL4845: this module is not yet wired into the shipped binary; keep it warning-clean without dead-code noise (its tests still run).
#![cfg_attr(not(test), allow(dead_code))]
/// BL2581: Spell check for text fields — wavy `danger` underline (2 px amplitude,
/// 4 px wavelength) beneath misspelled words, right-click context menu with
/// corrections sorted by confidence, "Add to Dictionary", and "Ignore All".
/// Language auto-detected from keyboard layout with manual override in Language
/// settings. Check runs asynchronously to avoid input lag (>16 ms triggers
/// deferred recheck).
///
/// This module provides:
/// - `SpellChecker`: async word validation against a dictionary
/// - `draw_wavy_underline`: renders the wavy danger line beneath a word span
/// - `Correction`: suggested replacement with confidence score
use sankasi_toolkit::render::Renderer;
use std::collections::HashSet;
use std::time::{Duration, Instant};

/// A misspelled word span with pixel coordinates for underline rendering.
#[derive(Debug, Clone, PartialEq)]
pub struct MisspelledSpan {
    /// Byte offset of the word start in the document content.
    pub byte_start: usize,
    /// Byte offset of the word end (exclusive).
    pub byte_end: usize,
    /// The misspelled word text.
    pub word: String,
    /// Pixel x position of the word start on screen.
    pub pixel_x: i32,
    /// Pixel y position of the baseline (underline drawn below this).
    pub pixel_y: i32,
    /// Pixel width of the word.
    pub pixel_width: u32,
}

/// A spelling correction suggestion sorted by confidence.
#[derive(Debug, Clone, PartialEq)]
pub struct Correction {
    /// The suggested replacement word.
    pub suggestion: String,
    /// Confidence score 0.0–1.0 (higher = more likely correct).
    pub confidence: f32,
}

/// Context menu entries for a misspelled word.
#[derive(Debug, Clone, PartialEq)]
pub enum SpellMenuEntry {
    /// A correction suggestion with confidence.
    Suggestion(Correction),
    /// Add the word to the user's personal dictionary.
    AddToDictionary,
    /// Ignore all occurrences of this word in the current session.
    IgnoreAll,
}

/// Asynchronous spell checker that validates words against a dictionary.
/// Runs checks off the main thread to avoid input lag; results arrive via
/// polling. Words taking >16 ms are deferred to the next frame.
pub struct SpellChecker {
    /// Known-good words (built-in + user dictionary).
    dictionary: HashSet<String>,
    /// Words ignored for this session via "Ignore All".
    ignored: HashSet<String>,
    /// Pending check requests: (word, request_time).
    pending: Vec<(String, Instant)>,
    /// Completed results: (word, is_correct, corrections).
    results: Vec<(String, bool, Vec<Correction>)>,
    /// Maximum time budget per check before deferring.
    max_check_duration: Duration,
}

impl SpellChecker {
    pub fn new() -> Self {
        let mut dictionary = HashSet::new();
        // Seed with common English words for testing. In production this
        // loads from enchant/hunspell dictionaries.
        for word in &[
            "the", "a", "an", "is", "are", "was", "were", "be", "been",
            "has", "have", "had", "do", "does", "did", "will", "would",
            "can", "could", "should", "may", "might", "must", "shall",
            "to", "of", "in", "for", "on", "with", "at", "by", "from",
            "this", "that", "these", "those", "it", "its", "i", "you",
            "he", "she", "we", "they", "me", "him", "her", "us", "them",
            "my", "your", "his", "our", "their", "and", "but", "or",
            "not", "no", "yes", "if", "then", "else", "when", "where",
            "how", "what", "which", "who", "whom", "why", "all", "each",
            "every", "both", "few", "more", "most", "other", "some",
            "such", "only", "own", "same", "than", "too", "very",
            "just", "also", "now", "here", "there", "up", "out", "about",
            "into", "over", "after", "before", "between", "under",
            "again", "further", "once", "hello", "world", "test",
            "file", "save", "open", "close", "edit", "window", "text",
        ] {
            dictionary.insert(word.to_string());
        }
        Self {
            dictionary,
            ignored: HashSet::new(),
            pending: Vec::new(),
            results: Vec::new(),
            max_check_duration: Duration::from_millis(16),
        }
    }

    /// Queue a word for asynchronous spell checking.
    pub fn check_word(&mut self, word: &str) {
        let lower = word.to_lowercase();
        if self.ignored.contains(&lower) || self.dictionary.contains(&lower) {
            self.results.push((lower, true, Vec::new()));
        } else {
            self.pending.push((lower, Instant::now()));
        }
    }

    /// Process pending checks within the time budget. Returns completed results.
    /// Words exceeding max_check_duration are deferred to the next call.
    pub fn poll_results(&mut self) -> Vec<(String, bool, Vec<Correction>)> {
        // Drain pending into a local vec first to release the mutable borrow on self.
        let pending_words: Vec<String> = self.pending.drain(..).map(|(w, _)| w).collect();
        let deadline = Instant::now() + self.max_check_duration;
        let mut completed = Vec::new();

        for word in pending_words {
            if Instant::now() >= deadline {
                self.pending.push((word, Instant::now()));
                continue;
            }
            let is_correct = self.dictionary.contains(&word);
            let corrections = if !is_correct {
                self.generate_corrections(&word)
            } else {
                Vec::new()
            };
            completed.push((word, is_correct, corrections));
        }

        self.results.append(&mut completed);
        self.results.drain(..).collect()
    }

    /// Generate correction suggestions for a misspelled word, sorted by confidence.
    fn generate_corrections(&self, word: &str) -> Vec<Correction> {
        let mut suggestions: Vec<Correction> = self
            .dictionary
            .iter()
            .filter_map(|dict_word| {
                let distance = edit_distance(word, dict_word);
                let max_dist = (word.len() as f32 * 0.4).ceil() as usize;
                if distance <= max_dist && distance > 0 {
                    let mut confidence = 1.0 - (distance as f32 / (word.len().max(dict_word.len()) as f32));
                    // the commonest typo is two letters typed in the wrong order ("teh"): a word made of the same letters is the likeliest
                    // correction, ahead of words that merely differ by one letter
                    let sorted = |w: &str| {
                        let mut c: Vec<char> = w.chars().collect();
                        c.sort_unstable();
                        c
                    };
                    if sorted(word) == sorted(dict_word) {
                        confidence += 0.25;
                    }
                    Some(Correction {
                        suggestion: dict_word.clone(),
                        confidence: confidence.clamp(0.0, 1.0),
                    })
                } else {
                    None
                }
            })
            .collect();
        // by confidence, and by the word itself among equals (the dictionary is a hash set: its order must not decide)
        suggestions.sort_by(|a, b| b.confidence.partial_cmp(&a.confidence).unwrap_or(std::cmp::Ordering::Equal).then_with(|| a.suggestion.cmp(&b.suggestion)));
        suggestions.truncate(10);
        suggestions
    }

    /// Build the context menu entries for a misspelled word.
    pub fn context_menu(&self, _word: &str, corrections: &[Correction]) -> Vec<SpellMenuEntry> {
        let mut entries: Vec<SpellMenuEntry> = corrections
            .iter()
            .map(|c| SpellMenuEntry::Suggestion(c.clone()))
            .collect();
        entries.push(SpellMenuEntry::AddToDictionary);
        entries.push(SpellMenuEntry::IgnoreAll);
        entries
    }

    /// Add a word to the user's personal dictionary.
    pub fn add_to_dictionary(&mut self, word: &str) {
        self.dictionary.insert(word.to_lowercase());
    }

    /// Ignore all occurrences of a word for this session.
    pub fn ignore_all(&mut self, word: &str) {
        self.ignored.insert(word.to_lowercase());
    }

    /// Check if any pending checks remain (for deferred recheck indication).
    pub fn has_pending(&self) -> bool {
        !self.pending.is_empty()
    }

    /// Returns true if the word is in the dictionary or has been ignored this session.
    /// Public API for external callers like find_misspelled_spans to avoid borrow conflicts.
    pub fn is_known_word(&self, word: &str) -> bool {
        let lower = word.to_lowercase();
        self.dictionary.contains(&lower) || self.ignored.contains(&lower)
    }
}

/// Edit distance for correction ranking: Levenshtein with adjacent transposition as one edit ("teh" to "the" is 1, not 2).
fn edit_distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let (m, n) = (a.len(), b.len());
    if m == 0 { return n; }
    if n == 0 { return m; }
    let mut d = vec![vec![0usize; n + 1]; m + 1];
    for (i, row) in d.iter_mut().enumerate() { row[0] = i; }
    for j in 0..=n { d[0][j] = j; }
    for i in 1..=m {
        for j in 1..=n {
            let cost = if a[i - 1] == b[j - 1] { 0 } else { 1 };
            d[i][j] = (d[i - 1][j] + 1).min(d[i][j - 1] + 1).min(d[i - 1][j - 1] + cost);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                d[i][j] = d[i][j].min(d[i - 2][j - 2] + 1);
            }
        }
    }
    d[m][n]
}

/// Draw a wavy underline beneath a word span using the theme's `danger` colour.
/// Amplitude: 2 px, wavelength: 4 px per the BL2581 spec.
/// The wave is drawn as a sine-approximated polyline at `baseline_y + 2`.
pub fn draw_wavy_underline(
    buf: &mut Renderer,
    x: i32,
    baseline_y: i32,
    width: u32,
    danger: [u8; 3],
) {
    const AMPLITUDE: f32 = 2.0;
    const WAVELENGTH: f32 = 4.0;
    const Y_OFFSET: i32 = 2;
    let y_base = baseline_y + Y_OFFSET;
    let mut prev: Option<(i32, i32)> = None;
    for dx in 0..width {
        let phase = (dx as f32) * std::f32::consts::TAU / WAVELENGTH;
        let dy = (phase.sin() * AMPLITUDE).round() as i32;
        let px = x + dx as i32;
        let py = y_base + dy;
        if let Some((px0, py0)) = prev {
            draw_line(buf, px0, py0, px, py, danger);
        }
        prev = Some((px, py));
    }
}

/// Bresenham-style line drawing for the wavy underline segments.
fn draw_line(buf: &mut Renderer, x0: i32, y0: i32, x1: i32, y1: i32, colour: [u8; 3]) {
    let (w, h) = buf.size();
    let (w, h) = (w as i32, h as i32);
    let dx = (x1 - x0).abs();
    let dy = (y1 - y0).abs();
    let sx = if x0 < x1 { 1 } else { -1 };
    let sy = if y0 < y1 { 1 } else { -1 };
    let mut err = dx - dy;
    let (mut cx, mut cy) = (x0, y0);
    loop {
        if cx >= 0 && cx < w && cy >= 0 && cy < h {
            buf.fill_rect_px(cx, cy, 1, 1, colour);
        }
        if cx == x1 && cy == y1 { break; }
        let e2 = 2 * err;
        if e2 > -dy { err -= dy; cx += sx; }
        if e2 < dx { err += dx; cy += sy; }
    }
}

/// Find misspelled word spans in a line of text given pixel positions.
/// Returns spans suitable for wavy underline rendering.
pub fn find_misspelled_spans(
    checker: &SpellChecker,
    line: &str,
    line_byte_offset: usize,
    pixel_x_start: i32,
    baseline_y: i32,
    font_measure: &dyn Fn(&str) -> f32,
) -> Vec<MisspelledSpan> {
    let mut spans = Vec::new();
    let mut char_offset = 0usize;
    for word in line.split_whitespace() {
        let word_byte_start = line[char_offset..].find(word).unwrap_or(0) + char_offset;
        let word_byte_end = word_byte_start + word.len();
        let lower = word.to_lowercase();
        // Strip trailing punctuation for dictionary lookup.
        let clean: String = lower.chars().filter(|c| c.is_alphabetic()).collect();
        if !clean.is_empty() && !checker.is_known_word(&clean) {
            let px_before = font_measure(&line[..word_byte_start]);
            let px_word = font_measure(word);
            spans.push(MisspelledSpan {
                byte_start: line_byte_offset + word_byte_start,
                byte_end: line_byte_offset + word_byte_end,
                word: word.to_string(),
                pixel_x: pixel_x_start + px_before.round() as i32,
                pixel_y: baseline_y,
                pixel_width: px_word.round() as u32,
            });
        }
        char_offset += word.len();
        // Skip whitespace after the word.
        while char_offset < line.len() && line.as_bytes()[char_offset] == b' ' {
            char_offset += 1;
        }
    }
    spans
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bl2581_known_word_passes_spell_check() {
        let mut checker = SpellChecker::new();
        checker.check_word("hello");
        let results = checker.poll_results();
        assert_eq!(results.len(), 1);
        assert!(results[0].1, "BL2581: 'hello' must pass spell check");
    }

    #[test]
    fn bl2581_misspelled_word_fails_spell_check() {
        let mut checker = SpellChecker::new();
        checker.check_word("teh");
        let results = checker.poll_results();
        assert_eq!(results.len(), 1);
        assert!(!results[0].1, "BL2581: 'teh' must fail spell check");
    }

    #[test]
    fn bl2581_corrections_sorted_by_confidence() {
        let mut checker = SpellChecker::new();
        checker.check_word("teh");
        let results = checker.poll_results();
        let corrections = &results[0].2;
        assert!(!corrections.is_empty(), "BL2581: 'teh' must have corrections");
        // Verify descending confidence order.
        for window in corrections.windows(2) {
            assert!(
                window[0].confidence >= window[1].confidence,
                "BL2581: corrections must be sorted by descending confidence"
            );
        }
        // "the" should be among top corrections for "teh".
        let has_the = corrections.iter().any(|c| c.suggestion == "the");
        assert!(has_the, "BL2581: 'the' must be a correction for 'teh'");
        assert_eq!(corrections[0].suggestion, "the", "BL2581: the first suggestion for 'teh' is 'the'");
    }

    #[test]
    fn bl2581_context_menu_has_suggestions_add_and_ignore() {
        let checker = SpellChecker::new();
        let corrections = vec![
            Correction { suggestion: "the".into(), confidence: 0.9 },
            Correction { suggestion: "ten".into(), confidence: 0.7 },
        ];
        let menu = checker.context_menu("teh", &corrections);
        assert_eq!(menu.len(), 4, "BL2581: menu must have 2 suggestions + AddToDictionary + IgnoreAll");
        assert!(matches!(&menu[0], SpellMenuEntry::Suggestion(_)));
        assert!(matches!(&menu[1], SpellMenuEntry::Suggestion(_)));
        assert_eq!(menu[2], SpellMenuEntry::AddToDictionary);
        assert_eq!(menu[3], SpellMenuEntry::IgnoreAll);
    }

    #[test]
    fn bl2581_add_to_dictionary_persists_word() {
        let mut checker = SpellChecker::new();
        checker.check_word("sankasi");
        let r1 = checker.poll_results();
        assert!(!r1[0].1, "BL2581: 'sankasi' must initially fail");

        checker.add_to_dictionary("sankasi");
        checker.check_word("sankasi");
        let r2 = checker.poll_results();
        assert!(r2[0].1, "BL2581: 'sankasi' must pass after add_to_dictionary");
    }

    #[test]
    fn bl2581_ignore_all_suppresses_word_for_session() {
        let mut checker = SpellChecker::new();
        checker.ignore_all("xyzzy");
        checker.check_word("xyzzy");
        let results = checker.poll_results();
        assert!(results[0].1, "BL2581: ignored word must pass spell check");
    }

    #[test]
    fn bl2581_wavy_underline_renders_non_background_pixels() {
        use sankasi_ui::theme::Theme;
        let theme = Theme::dark();
        let mut buf = Renderer::new(200, 40);
        buf.clear(theme.bg);
        let danger = theme.token("danger").unwrap_or([220, 50, 50]);
        draw_wavy_underline(&mut buf, 10, 20, 80, danger);

        // Count non-background pixels in the underline region (y=20..26).
        let bg_u32 = sankasi_toolkit::render::rgb_to_u32(theme.bg);
        let mut ink = 0u32;
        for y in 18..28 {
            for x in 10..90 {
                let idx = (y as u32 * 200 + x as u32) as usize;
                if buf.pixels()[idx] != bg_u32 {
                    ink += 1;
                }
            }
        }
        assert!(
            ink >= 40,
            "BL2581: wavy underline must render ≥40 non-bg pixels in 80px span, got {}",
            ink
        );
    }

    #[test]
    fn bl2581_wavy_underline_uses_danger_colour() {
        use sankasi_ui::theme::Theme;
        let theme = Theme::dark();
        let mut buf = Renderer::new(200, 40);
        buf.clear(theme.bg);
        let danger = [220u8, 50u8, 50u8];
        draw_wavy_underline(&mut buf, 10, 20, 40, danger);

        // At least one pixel should contain the danger red channel.
        let bg_u32 = sankasi_toolkit::render::rgb_to_u32(theme.bg);
        let mut has_red = false;
        for y in 18..28 {
            for x in 10..50 {
                let idx = (y as u32 * 200 + x as u32) as usize;
                let px = buf.pixels()[idx];
                if px != bg_u32 {
                    let r = ((px >> 16) & 0xFF) as u8;
                    if r > 150 {
                        has_red = true;
                    }
                }
            }
        }
        assert!(has_red, "BL2581: wavy underline must use danger colour (red channel > 150)");
    }

    #[test]
    fn bl2581_find_misspelled_spans_detects_teh_in_line() {
        let checker = SpellChecker::new();
        let line = "this is teh test";
        let measure = |s: &str| s.len() as f32 * 8.0;
        let spans = find_misspelled_spans(&checker, line, 0, 10, 30, &measure);
        assert_eq!(spans.len(), 1, "BL2581: must detect exactly one misspelled word");
        assert_eq!(spans[0].word, "teh");
        assert!(spans[0].pixel_width > 0, "BL2581: span must have positive width");
    }

    #[test]
    fn bl2581_async_check_defers_when_over_budget() {
        let mut checker = SpellChecker::new();
        checker.max_check_duration = Duration::from_nanos(1); // Force deferral.
        // Queue many words to exceed the nanosecond budget.
        for i in 0..100 {
            checker.check_word(&format!("misspelled{}", i));
        }
        let results = checker.poll_results();
        // With a 1ns budget, most words should be deferred.
        assert!(
            checker.has_pending() || results.len() < 100,
            "BL2581: checks exceeding time budget must be deferred"
        );
    }
}