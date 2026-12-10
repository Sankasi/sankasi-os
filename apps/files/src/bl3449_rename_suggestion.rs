//! BL3449: Conflict dialog rename suggestion — non-colliding auto-rename.
//!
//! When destination exists, pre-filled rename field appends " (copy)" or
//! next available numeric suffix " (2)", " (3)". Suggestion computed within
//! `instant` token (80 ms per look-and-feel.md §9). User can edit suggestion
//! before confirming. Suggestion respects filename extension placement.
//! Design decision: suggestion text colour `text_secondary`.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use std::collections::HashSet;
use std::time::{Duration, Instant};

// ---------------------------------------------------------------------------
// Constants — timing
// ---------------------------------------------------------------------------

/// Suggestion computation budget: instant 80 ms per look-and-feel.md §9.
pub const SUGGESTION_BUDGET_MS: u64 = 80;

// ---------------------------------------------------------------------------
// Constants — typography / colour
// ---------------------------------------------------------------------------

/// Suggestion text colour token.
pub const SUGGESTION_COLOUR_TOKEN: &str = "text_secondary";

/// Suggestion font role: body 14/20 per look-and-feel.md §5.
pub const SUGGESTION_FONT_SIZE: f32 = 14.0;

/// Suggestion line-height.
pub const SUGGESTION_LINE_HEIGHT: f32 = 20.0;

// ---------------------------------------------------------------------------
// Filename splitting
// ---------------------------------------------------------------------------

/// Split a filename into stem and extension, handling compound extensions
/// like `.tar.gz` by splitting on the first dot after the stem.
///
/// Returns `(stem, ext_with_dot)` where ext includes the leading dot.
/// Files with no extension return `(name, "")`.
pub fn split_filename(name: &str) -> (&str, &str) {
    // Handle hidden files (starting with dot): ".bashrc" has no extension.
    let search_from = if name.starts_with('.') && !name[1..].contains('.') {
        name.len()
    } else {
        // Find the first dot that isn't at position 0.
        name[1..].find('.').map(|i| i + 1).unwrap_or(name.len())
    };

    if search_from >= name.len() {
        (name, "")
    } else {
        (&name[..search_from], &name[search_from..])
    }
}

// ---------------------------------------------------------------------------
// Suggestion generation
// ---------------------------------------------------------------------------

/// Generate a non-colliding rename suggestion given the original filename
/// and the set of existing names in the destination directory.
///
/// Strategy:
/// 1. Try `stem (copy).ext` first.
/// 2. If that collides, try `stem (2).ext`, `stem (3).ext`, etc.
/// 3. Always places suffix before the extension.
///
/// Returns the suggested filename. Computation is O(n) where n is the
/// number of existing names, well within the 80 ms budget.
pub fn suggest_rename(original: &str, existing_names: &[&str]) -> String {
    let (stem, ext) = split_filename(original);
    let existing: HashSet<&str> = existing_names.iter().copied().collect();

    // Try " (copy)" first.
    let copy_name = format!("{} (copy){}", stem, ext);
    if !existing.contains(copy_name.as_str()) {
        return copy_name;
    }

    // Try numeric suffixes starting from 2.
    for n in 2..=999 {
        let candidate = format!("{} ({}){}", stem, n, ext);
        if !existing.contains(candidate.as_str()) {
            return candidate;
        }
    }

    // Fallback (should never reach here in practice).
    format!("{} (999){}", stem, ext)
}

/// Measure how long suggestion computation takes.
pub fn measure_suggestion(original: &str, existing_names: &[&str]) -> (String, Duration) {
    let start = Instant::now();
    let suggestion = suggest_rename(original, existing_names);
    let elapsed = start.elapsed();
    (suggestion, elapsed)
}

/// Check whether a suggestion was computed within the instant budget.
pub fn within_budget(elapsed: Duration) -> bool {
    elapsed.as_millis() as u64 <= SUGGESTION_BUDGET_MS
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl3449_tests {
    use super::*;

    // -- Constants --------------------------------------------------------

    #[test]
    fn bl3449_suggestion_budget_is_instant_80ms() {
        assert_eq!(
            SUGGESTION_BUDGET_MS, 80,
            "BL3449: suggestion must compute within instant (80 ms) per look-and-feel.md §9"
        );
    }

    #[test]
    fn bl3449_suggestion_colour_is_text_secondary() {
        assert_eq!(SUGGESTION_COLOUR_TOKEN, "text_secondary");
    }

    #[test]
    fn bl3449_suggestion_font_is_body_14_20() {
        assert_eq!(SUGGESTION_FONT_SIZE, 14.0);
        assert_eq!(SUGGESTION_LINE_HEIGHT, 20.0);
    }

    // -- Filename splitting -----------------------------------------------

    #[test]
    fn bl3449_split_simple_extension() {
        let (stem, ext) = split_filename("report.pdf");
        assert_eq!(stem, "report");
        assert_eq!(ext, ".pdf");
    }

    #[test]
    fn bl3449_split_compound_extension() {
        let (stem, ext) = split_filename("archive.tar.gz");
        assert_eq!(stem, "archive");
        assert_eq!(ext, ".tar.gz");
    }

    #[test]
    fn bl3449_split_no_extension() {
        let (stem, ext) = split_filename("Makefile");
        assert_eq!(stem, "Makefile");
        assert_eq!(ext, "");
    }

    #[test]
    fn bl3449_split_hidden_file_no_ext() {
        let (stem, ext) = split_filename(".bashrc");
        assert_eq!(stem, ".bashrc");
        assert_eq!(ext, "");
    }

    #[test]
    fn bl3449_split_hidden_file_with_ext() {
        let (stem, ext) = split_filename(".config.json");
        assert_eq!(stem, ".config");
        assert_eq!(ext, ".json");
    }

    #[test]
    fn bl3449_split_multiple_dots() {
        let (stem, ext) = split_filename("my.photo.backup.jpg");
        assert_eq!(stem, "my");
        assert_eq!(ext, ".photo.backup.jpg");
    }

    // -- Suggestion generation --------------------------------------------

    #[test]
    fn bl3449_first_suggestion_is_copy() {
        let suggestion = suggest_rename("report.pdf", &["report.pdf"]);
        assert_eq!(suggestion, "report (copy).pdf");
    }

    #[test]
    fn bl3449_copy_collides_uses_numeric() {
        let suggestion = suggest_rename("report.pdf", &["report.pdf", "report (copy).pdf"]);
        assert_eq!(suggestion, "report (2).pdf");
    }

    #[test]
    fn bl3449_sequential_numeric_suffixes() {
        let existing = vec![
            "report.pdf",
            "report (copy).pdf",
            "report (2).pdf",
            "report (3).pdf",
        ];
        let suggestion = suggest_rename("report.pdf", &existing);
        assert_eq!(suggestion, "report (4).pdf");
    }

    #[test]
    fn bl3449_no_extension_gets_suffix() {
        let suggestion = suggest_rename("Makefile", &["Makefile"]);
        assert_eq!(suggestion, "Makefile (copy)");
    }

    #[test]
    fn bl3449_no_extension_numeric() {
        let suggestion = suggest_rename("Makefile", &["Makefile", "Makefile (copy)"]);
        assert_eq!(suggestion, "Makefile (2)");
    }

    #[test]
    fn bl3449_compound_extension_preserved() {
        let suggestion = suggest_rename("backup.tar.gz", &["backup.tar.gz"]);
        assert_eq!(suggestion, "backup (copy).tar.gz");
    }

    #[test]
    fn bl3449_compound_extension_numeric() {
        let existing = vec!["data.tar.gz", "data (copy).tar.gz"];
        let suggestion = suggest_rename("data.tar.gz", &existing);
        assert_eq!(suggestion, "data (2).tar.gz");
    }

    #[test]
    fn bl3449_empty_existing_returns_copy() {
        let suggestion = suggest_rename("file.txt", &[]);
        assert_eq!(suggestion, "file (copy).txt");
    }

    #[test]
    fn bl3449_original_not_in_existing_still_suggests_copy() {
        // Even if the original doesn't collide, we always suggest a rename
        // because this function is only called when a conflict exists.
        let suggestion = suggest_rename("report.pdf", &["other.pdf"]);
        assert_eq!(suggestion, "report (copy).pdf");
    }

    #[test]
    fn bl3449_hidden_file_suggestion() {
        let suggestion = suggest_rename(".gitignore", &[".gitignore"]);
        assert_eq!(suggestion, ".gitignore (copy)");
    }

    // -- Budget compliance ------------------------------------------------

    #[test]
    fn bl3449_suggestion_within_budget_small_set() {
        let existing = vec!["report.pdf"];
        let (_, elapsed) = measure_suggestion("report.pdf", &existing);
        assert!(
            within_budget(elapsed),
            "BL3449: suggestion took {:?}, exceeding 80 ms budget",
            elapsed
        );
    }

    #[test]
    fn bl3449_suggestion_within_budget_large_set() {
        // Simulate a directory with 500 files.
        let existing: Vec<String> = (0..500)
            .map(|i| format!("file_{}.txt", i))
            .collect();
        let existing_refs: Vec<&str> = existing.iter().map(|s| s.as_str()).collect();
        let (_, elapsed) = measure_suggestion("new_file.txt", &existing_refs);
        assert!(
            within_budget(elapsed),
            "BL3449: suggestion with 500 existing files took {:?}, exceeding 80 ms",
            elapsed
        );
    }

    #[test]
    fn bl3449_suggestion_within_budget_worst_case() {
        // Worst case: " (copy)" and many numeric suffixes all taken.
        let mut existing: Vec<String> = vec!["report.pdf".into(), "report (copy).pdf".into()];
        for i in 2..=50 {
            existing.push(format!("report ({}).pdf", i));
        }
        let existing_refs: Vec<&str> = existing.iter().map(|s| s.as_str()).collect();
        let (suggestion, elapsed) = measure_suggestion("report.pdf", &existing_refs);
        assert_eq!(suggestion, "report (51).pdf");
        assert!(
            within_budget(elapsed),
            "BL3449: worst-case suggestion took {:?}, exceeding 80 ms",
            elapsed
        );
    }

    // -- Full workflow: copy report.pdf into folder with existing ---------

    #[test]
    fn bl3449_full_workflow_report_pdf_conflict() {
        let existing = vec!["report.pdf"];
        let suggestion = suggest_rename("report.pdf", &existing);
        assert_eq!(
            suggestion, "report (copy).pdf",
            "BL3449: first conflict must suggest ' (copy)' suffix"
        );

        // Verify extension is correctly placed after suffix.
        let (stem, ext) = split_filename(&suggestion);
        assert_eq!(stem, "report (copy)");
        assert_eq!(ext, ".pdf");
    }

    #[test]
    fn bl3449_full_workflow_multiple_conflicts() {
        let mut existing = vec!["report.pdf".to_string()];

        // Simulate successive copies.
        for expected_suffix in &[" (copy)", " (2)", " (3)", " (4)"] {
            let refs: Vec<&str> = existing.iter().map(|s| s.as_str()).collect();
            let suggestion = suggest_rename("report.pdf", &refs);
            let expected = format!("report{}.pdf", expected_suffix);
            assert_eq!(suggestion, expected);
            existing.push(suggestion);
        }
    }

    #[test]
    fn bl3449_full_workflow_edit_before_confirm() {
        // The suggestion is editable; verify the model produces a valid
        // starting point that the user can modify.
        let existing = vec!["photo.jpg"];
        let suggestion = suggest_rename("photo.jpg", &existing);
        assert_eq!(suggestion, "photo (copy).jpg");

        // User edits to "photo_vacation.jpg" — the model doesn't prevent this.
        // We just verify the initial suggestion was correct.
        assert!(suggestion.ends_with(".jpg"));
        assert!(suggestion.contains("(copy)"));
    }
}