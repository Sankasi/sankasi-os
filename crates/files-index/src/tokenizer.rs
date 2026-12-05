//! BL3217: Full-text search tokenizer for Files content index.
//!
//! Tokenizes plain text, markdown, and PDF metadata for FTS5 indexing.
//! Respects CJK character boundaries (each CJK character is its own token),
//! strips diacritics for ASCII fallback matching, enforces a 10 MB max
//! indexed file size, and skips binary files.

/// BL3217: Maximum file size eligible for full-text indexing (10 MB).
pub const MAX_INDEXED_FILE_SIZE: u64 = 10 * 1024 * 1024;

/// BL3217: Extensions eligible for plain-text / markdown indexing.
pub const TEXT_EXTENSIONS: [&str; 6] = ["txt", "md", "markdown", "rst", "org", "csv"];

/// BL3217: Whether a file extension is eligible for text indexing.
pub fn is_text_extension(path: &std::path::Path) -> bool {
    path.extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .is_some_and(|e| TEXT_EXTENSIONS.contains(&e.as_str()))
}

/// BL3217: Whether a file should be skipped because it exceeds the size limit.
pub fn exceeds_size_limit(metadata: &std::fs::Metadata) -> bool {
    metadata.len() > MAX_INDEXED_FILE_SIZE
}

/// BL3217: Heuristic check for binary content. Returns true if the first 8 KB
/// contain null bytes or a high ratio of non-printable characters.
pub fn is_binary(data: &[u8]) -> bool {
    let sample = &data[..data.len().min(8192)];
    if sample.is_empty() {
        return false;
    }
    // Null byte presence is a strong binary signal.
    if sample.contains(&0) {
        return true;
    }
    // Count non-printable, non-whitespace bytes.
    let non_printable = sample
        .iter()
        .filter(|&&b| b < 0x20 && b != b'\n' && b != b'\r' && b != b'\t')
        .count();
    // More than 10% non-printable → binary.
    non_printable as f64 / sample.len() as f64 > 0.10
}

/// BL3217: Strip diacritics from a string for ASCII fallback matching.
/// Maps common accented Latin characters to their base forms.
/// Characters without a mapping are kept as-is (including CJK).
pub fn strip_diacritics(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            'À' | 'Á' | 'Â' | 'Ã' | 'Ä' | 'Å' | 'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' => out.push('a'),
            'Æ' | 'æ' => out.push_str("ae"),
            'Ç' | 'ç' => out.push('c'),
            'È' | 'É' | 'Ê' | 'Ë' | 'è' | 'é' | 'ê' | 'ë' => out.push('e'),
            'Ì' | 'Í' | 'Î' | 'Ï' | 'ì' | 'í' | 'î' | 'ï' => out.push('i'),
            'Ð' | 'ð' => out.push('d'),
            'Ñ' | 'ñ' => out.push('n'),
            'Ò' | 'Ó' | 'Ô' | 'Õ' | 'Ö' | 'Ø' | 'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' => out.push('o'),
            'Ù' | 'Ú' | 'Û' | 'Ü' | 'ù' | 'ú' | 'û' | 'ü' => out.push('u'),
            'Ý' | 'ý' | 'ÿ' => out.push('y'),
            'Þ' | 'þ' => out.push_str("th"),
            'ß' => out.push_str("ss"),
            _ => out.push(ch),
        }
    }
    out
}

/// BL3217: Check whether a Unicode scalar value is a CJK ideograph.
/// Covers CJK Unified Ideographs (U+4E00–U+9FFF), Extension A (U+3400–U+4DBF),
/// Compatibility Ideographs (U+F900–U+FAFF), and CJK Symbols (U+3000–U+303F).
pub fn is_cjk(ch: char) -> bool {
    matches!(ch,
        '\u{3000}'..='\u{303F}' |
        '\u{3040}'..='\u{309F}' | // Hiragana
        '\u{30A0}'..='\u{30FF}' | // Katakana
        '\u{3130}'..='\u{318F}' | // Hangul Compatibility Jamo
        '\u{3400}'..='\u{4DBF}' |
        '\u{4E00}'..='\u{9FFF}' |
        '\u{AC00}'..='\u{D7AF}' | // Hangul Syllables
        '\u{F900}'..='\u{FAFF}' |
        '\u{20000}'..='\u{2A6DF}' |
        '\u{2A700}'..='\u{2B73F}' |
        '\u{2B740}'..='\u{2B81F}' |
        '\u{2B820}'..='\u{2CEAF}' |
        '\u{2CEB0}'..='\u{2EBEF}' |
        '\u{30000}'..='\u{3134F}'
    )
}

/// BL3217: Tokenize text respecting CJK boundaries.
/// CJK characters each become individual tokens; Latin runs are split on
/// whitespace/punctuation. All tokens are lowercased and diacritics-stripped.
pub fn tokenize(text: &str) -> Vec<String> {
    let normalized = strip_diacritics(text);
    let mut tokens = Vec::new();
    let mut latin_buf = String::new();

    for ch in normalized.chars() {
        if is_cjk(ch) {
            // Flush any pending Latin token.
            if !latin_buf.is_empty() {
                let t = latin_buf.trim().to_lowercase();
                if !t.is_empty() {
                    tokens.push(t);
                }
                latin_buf.clear();
            }
            // Each CJK character is its own token.
            tokens.push(ch.to_string());
        } else if ch.is_whitespace() || ch.is_ascii_punctuation() {
            // Boundary for Latin tokens.
            if !latin_buf.is_empty() {
                let t = latin_buf.trim().to_lowercase();
                if !t.is_empty() {
                    tokens.push(t);
                }
                latin_buf.clear();
            }
        } else {
            latin_buf.push(ch);
        }
    }
    // Flush trailing Latin token.
    if !latin_buf.is_empty() {
        let t = latin_buf.trim().to_lowercase();
        if !t.is_empty() {
            tokens.push(t);
        }
    }
    tokens
}

/// BL3217: Prepare file content for indexing. Reads up to MAX_INDEXED_FILE_SIZE,
/// checks for binary content, and returns tokenized text.
/// Returns None if the file should be skipped (too large or binary).
pub fn prepare_for_index(data: &[u8]) -> Option<Vec<String>> {
    if data.len() as u64 > MAX_INDEXED_FILE_SIZE {
        return None;
    }
    if is_binary(data) {
        return None;
    }
    let text = String::from_utf8_lossy(data);
    Some(tokenize(&text))
}

#[cfg(test)]
mod bl3217_tests {
    use super::*;

    // -- Constants --------------------------------------------------------

    #[test]
    fn bl3217_max_file_size_is_10mb() {
        assert_eq!(MAX_INDEXED_FILE_SIZE, 10 * 1024 * 1024,
            "BL3217: max indexed file size must be 10 MB");
    }

    #[test]
    fn bl3217_text_extensions_include_markdown() {
        assert!(TEXT_EXTENSIONS.contains(&"md"));
        assert!(TEXT_EXTENSIONS.contains(&"markdown"));
        assert!(TEXT_EXTENSIONS.contains(&"txt"));
    }

    // -- File eligibility -------------------------------------------------

    #[test]
    fn bl3217_is_text_extension_matches() {
        assert!(is_text_extension(std::path::Path::new("notes.md")));
        assert!(is_text_extension(std::path::Path::new("README.markdown")));
        assert!(is_text_extension(std::path::Path::new("data.txt")));
        assert!(!is_text_extension(std::path::Path::new("image.png")));
        assert!(!is_text_extension(std::path::Path::new("archive.zip")));
    }

    #[test]
    fn bl3217_exceeds_size_limit() {
        // Create a fake metadata via temp file.
        let dir = tempfile::tempdir().unwrap();
        let small = dir.path().join("small.txt");
        std::fs::write(&small, vec![b'a'; 100]).unwrap();
        let meta = std::fs::metadata(&small).unwrap();
        assert!(!exceeds_size_limit(&meta));

        // We can't easily create a 10+ MB file in a unit test, but we can
        // verify the threshold constant is correct (tested above).
    }

    // -- Binary detection -------------------------------------------------

    #[test]
    fn bl3217_plain_text_not_binary() {
        let data = b"Hello world, this is plain text.\nWith newlines.";
        assert!(!is_binary(data), "BL3217: plain text must not be detected as binary");
    }

    #[test]
    fn bl3217_null_byte_is_binary() {
        let data = b"Hello\x00world";
        assert!(is_binary(data), "BL3217: null byte must trigger binary detection");
    }

    #[test]
    fn bl3217_high_nonprintable_ratio_is_binary() {
        let data: Vec<u8> = (0..100).map(|i| if i % 3 == 0 { 0x01 } else { b'a' }).collect();
        assert!(is_binary(&data), "BL3217: high non-printable ratio must trigger binary");
    }

    #[test]
    fn bl3217_empty_data_not_binary() {
        assert!(!is_binary(&[]), "BL3217: empty data must not be binary");
    }

    // -- Diacritics stripping ---------------------------------------------

    #[test]
    fn bl3217_strip_diacritics_latin() {
        assert_eq!(strip_diacritics("café résumé naïve"), "cafe resume naive");
    }

    #[test]
    fn bl3217_strip_diacritics_preserves_cjk() {
        assert_eq!(strip_diacritics("東京タワー"), "東京タワー",
            "BL3217: CJK characters must be preserved through diacritics stripping");
    }

    #[test]
    fn bl3217_strip_diacritics_mixed() {
        assert_eq!(strip_diacritics("über 日本語 café"), "uber 日本語 cafe");
    }

    #[test]
    fn bl3217_strip_diacritics_special_chars() {
        assert_eq!(strip_diacritics("ß æ Þ"), "ss ae th");
    }

    // -- CJK detection ----------------------------------------------------

    #[test]
    fn bl3217_cjk_detection() {
        assert!(is_cjk('中'));
        assert!(is_cjk('日'));
        assert!(is_cjk('한'));
        assert!(!is_cjk('A'));
        assert!(!is_cjk('é'));
    }

    // -- Tokenization -----------------------------------------------------

    #[test]
    fn bl3217_tokenize_plain_latin() {
        let tokens = tokenize("Hello World");
        assert_eq!(tokens, vec!["hello", "world"]);
    }

    #[test]
    fn bl3217_tokenize_cjk_individual_tokens() {
        let tokens = tokenize("東京都");
        assert_eq!(tokens, vec!["東", "京", "都"],
            "BL3217: each CJK character must be an individual token");
    }

    #[test]
    fn bl3217_tokenize_mixed_cjk_latin() {
        let tokens = tokenize("Tokyo 東京 tower");
        assert_eq!(tokens, vec!["tokyo", "東", "京", "tower"],
            "BL3217: mixed CJK/Latin must tokenize correctly");
    }

    #[test]
    fn bl3217_tokenize_strips_diacritics() {
        let tokens = tokenize("café résumé");
        assert_eq!(tokens, vec!["cafe", "resume"],
            "BL3217: tokenizer must strip diacritics for ASCII fallback");
    }

    #[test]
    fn bl3217_tokenize_unaccented_matches_accented() {
        let accented = tokenize("café");
        let unaccented = tokenize("cafe");
        assert_eq!(accented, unaccented,
            "BL3217: unaccented search must match accented content");
    }

    #[test]
    fn bl3217_tokenize_handles_punctuation() {
        let tokens = tokenize("hello, world! foo-bar");
        assert_eq!(tokens, vec!["hello", "world", "foo", "bar"]);
    }

    #[test]
    fn bl3217_tokenize_empty_input() {
        assert!(tokenize("").is_empty());
        assert!(tokenize("   ").is_empty());
    }

    // -- prepare_for_index ------------------------------------------------

    #[test]
    fn bl3217_prepare_skips_binary() {
        let data = b"Hello\x00binary";
        assert!(prepare_for_index(data).is_none(),
            "BL3217: binary content must be skipped");
    }

    #[test]
    fn bl3217_prepare_indexes_text() {
        let data = "Hello world café".as_bytes();
        let tokens = prepare_for_index(data).expect("text must be indexed");
        assert_eq!(tokens, vec!["hello", "world", "cafe"]);
    }

    #[test]
    fn bl3217_prepare_skips_oversized() {
        // Data larger than MAX_INDEXED_FILE_SIZE.
        let data = vec![b'a'; (MAX_INDEXED_FILE_SIZE + 1) as usize];
        assert!(prepare_for_index(&data).is_none(),
            "BL3217: oversized content must be skipped");
    }

    // -- Performance: 50 files within 300 ms ------------------------------

    #[test]
    fn bl3217_fifty_files_tokenized_within_300ms() {
        use std::time::Instant;
        // Generate 50 markdown files worth of mixed CJK/Latin content.
        let contents: Vec<String> = (0..50)
            .map(|i| format!(
                "# Document {}\n\nThis is café résumé number {}. 東京タワー is a tower in Tokyo. Mixed über content.",
                i, i
            ))
            .collect();

        let start = Instant::now();
        let mut total_tokens = 0usize;
        for content in &contents {
            let tokens = tokenize(content);
            total_tokens += tokens.len();
        }
        let elapsed = start.elapsed();

        assert!(elapsed.as_millis() <= 300,
            "BL3217: tokenizing 50 files must complete within 300 ms, took {} ms",
            elapsed.as_millis());
        assert!(total_tokens > 500,
            "BL3217: 50 files must produce significant token count, got {}", total_tokens);
    }
}