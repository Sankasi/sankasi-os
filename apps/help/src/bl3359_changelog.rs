//! BL3359: Help app Changelog topic — renders markdown from CHANGELOG.md with
//! version headers as h2 (title3 role per look-and-feel.md §5), newest version
//! at top, each version entry links to its tag in the source repo, content area
//! scrolls independently of sidebar.
//!
//! Design decision: ship changelog as markdown so it is readable outside the app.

/// BL3359: Path where the changelog is installed on the target system.
pub const CHANGELOG_PATH: &str = "/usr/share/doc/sankasi-os/CHANGELOG.md";

/// BL3359: Source repository URL for tag links.
pub const SOURCE_REPO_URL: &str = "https://github.com/Sankasi/sankasi-os";

/// BL3359: Typography role for version headers (h2).
/// Per look-and-feel.md §5: title3 = 18 px / 24 px line-height, weight 650.
pub const VERSION_HEADER_SIZE: f32 = 18.0;
pub const VERSION_HEADER_LINE: f32 = 24.0;
pub const VERSION_HEADER_WEIGHT: u16 = 650;

/// BL3359: Body text size for changelog content.
pub const CHANGELOG_BODY_SIZE: f32 = 13.0;

/// BL3359: A parsed version entry from the changelog.
#[derive(Debug, Clone, PartialEq)]
pub struct VersionEntry {
    /// Version string (e.g. "0.1.261129").
    pub version: String,
    /// Tag URL in the source repository.
    pub tag_url: String,
    /// Markdown body lines for this version (everything after the header until next header).
    pub body_lines: Vec<String>,
}

impl VersionEntry {
    /// Rendered height estimate in pixels for layout/scroll calculations.
    /// Header line + body lines * body line height + spacing.
    pub fn estimated_height_px(&self) -> i32 {
        let header_h = VERSION_HEADER_LINE as i32 + 12; // header + spacing below
        let body_h = self.body_lines.len() as i32 * 18; // body line height
        header_h + body_h + 16 // trailing spacing before next entry
    }
}

/// BL3359: Parse changelog markdown into version entries, newest first.
///
/// Expects GitHub-style changelog with `## [version]` or `## version` headers.
/// Lines before the first version header are treated as preamble and skipped.
pub fn parse_changelog(markdown: &str) -> Vec<VersionEntry> {
    let mut entries = Vec::new();
    let mut current: Option<VersionEntry> = None;

    for line in markdown.lines() {
        if let Some(version) = extract_version_header(line) {
            // Save previous entry if any.
            if let Some(entry) = current.take() {
                entries.push(entry);
            }
            current = Some(VersionEntry {
                tag_url: tag_url_for_version(&version),
                version,
                body_lines: Vec::new(),
            });
        } else if let Some(ref mut entry) = current {
            // Accumulate body lines (skip leading blank lines after header).
            if !entry.body_lines.is_empty() || !line.trim().is_empty() {
                entry.body_lines.push(line.to_string());
            }
        }
        // Lines before first version header are preamble — skip.
    }

    // Push last entry.
    if let Some(entry) = current {
        entries.push(entry);
    }

    // Entries are already in document order (newest first in well-formed changelogs).
    // If the changelog has oldest-first ordering, reverse.
    // Heuristic: if first version < last version numerically, reverse.
    if entries.len() >= 2 {
        if let (Some(first), Some(last)) = (entries.first(), entries.last()) {
            if version_less_than(&first.version, &last.version) {
                entries.reverse();
            }
        }
    }

    entries
}

/// BL3359: Extract version string from a markdown h2 header line.
/// Matches `## [version]`, `## version`, `## [version] - date`, etc.
/// Returns None if the line is not a version header.
pub fn extract_version_header(line: &str) -> Option<String> {
    let trimmed = line.trim();
    if !trimmed.starts_with("## ") {
        return None;
    }
    let rest = trimmed[3..].trim();
    if rest.is_empty() {
        return None;
    }

    // Strip brackets: `[0.1.0]` → `0.1.0`
    let version_part = if rest.starts_with('[') {
        rest.find(']').map(|i| &rest[1..i]).unwrap_or(rest)
    } else {
        // Take until first space or end
        rest.split_whitespace().next().unwrap_or(rest)
    };

    // Must look like a version (contains at least one digit and one dot or dash).
    if version_part.is_empty() {
        return None;
    }
    let has_digit = version_part.chars().any(|c| c.is_ascii_digit());
    let has_sep = version_part.contains('.') || version_part.contains('-');
    if has_digit && has_sep {
        Some(version_part.to_string())
    } else {
        None
    }
}

/// BL3359: Build the tag URL for a given version string.
pub fn tag_url_for_version(version: &str) -> String {
    format!("{}/releases/tag/v{}", SOURCE_REPO_URL, version)
}

/// BL3359: Simple numeric version comparison for ordering detection.
/// Compares dot-separated numeric segments; non-numeric segments compared lexicographically.
fn version_less_than(a: &str, b: &str) -> bool {
    let a_parts: Vec<&str> = a.split('.').collect();
    let b_parts: Vec<&str> = b.split('.').collect();
    let len = a_parts.len().max(b_parts.len());
    for i in 0..len {
        let ap = a_parts.get(i).unwrap_or(&"0");
        let bp = b_parts.get(i).unwrap_or(&"0");
        match (ap.parse::<u64>(), bp.parse::<u64>()) {
            (Ok(an), Ok(bn)) => {
                if an != bn {
                    return an < bn;
                }
            }
            _ => {
                if ap != bp {
                    return ap < bp;
                }
            }
        }
    }
    false
}

/// BL3359: Total content height for scroll bounds calculation.
pub fn total_content_height(entries: &[VersionEntry]) -> i32 {
    entries.iter().map(|e| e.estimated_height_px()).sum()
}

/// BL3359: Clamp scroll offset to valid range [0, max_scroll].
pub fn clamp_scroll(offset: i32, content_height: i32, viewport_height: i32) -> i32 {
    let max_scroll = (content_height - viewport_height).max(0);
    offset.clamp(0, max_scroll)
}

#[cfg(test)]
mod bl3359_tests {
    use super::*;

    // -- Constants --------------------------------------------------------

    #[test]
    fn bl3359_changelog_path_is_correct() {
        assert_eq!(
            CHANGELOG_PATH, "/usr/share/doc/sankasi-os/CHANGELOG.md",
            "BL3359: changelog must be read from standard doc path"
        );
    }

    #[test]
    fn bl3359_version_header_uses_title3_role() {
        assert!(
            (VERSION_HEADER_SIZE - 18.0).abs() < 0.01,
            "BL3359: version header must use title3 size (18 px) per look-and-feel.md §5"
        );
        assert_eq!(
            VERSION_HEADER_WEIGHT, 650,
            "BL3359: version header must use title3 weight (650)"
        );
    }

    #[test]
    fn bl3359_source_repo_url_is_github() {
        assert!(
            SOURCE_REPO_URL.contains("github.com"),
            "BL3359: source repo must point to GitHub"
        );
    }

    // -- Version header extraction ----------------------------------------

    #[test]
    fn bl3359_extract_bracketed_version() {
        assert_eq!(
            extract_version_header("## [0.1.261129]"),
            Some("0.1.261129".to_string())
        );
    }

    #[test]
    fn bl3359_extract_version_with_date() {
        assert_eq!(
            extract_version_header("## [0.1.0] - 2026-11-29"),
            Some("0.1.0".to_string())
        );
    }

    #[test]
    fn bl3359_extract_plain_version() {
        assert_eq!(
            extract_version_header("## 0.2.0"),
            Some("0.2.0".to_string())
        );
    }

    #[test]
    fn bl3359_non_header_returns_none() {
        assert_eq!(extract_version_header("# Title"), None);
        assert_eq!(extract_version_header("### Subsection"), None);
        assert_eq!(extract_version_header("Just text"), None);
        assert_eq!(extract_version_header(""), None);
    }

    #[test]
    fn bl3359_non_version_h2_returns_none() {
        assert_eq!(extract_version_header("## Features"), None);
        assert_eq!(extract_version_header("## Changelog"), None);
    }

    // -- Tag URL generation -----------------------------------------------

    #[test]
    fn bl3359_tag_url_format() {
        let url = tag_url_for_version("0.1.261129");
        assert_eq!(
            url, "https://github.com/Sankasi/sankasi-os/releases/tag/v0.1.261129",
            "BL3359: tag URL must follow releases/tag/v{{version}} pattern"
        );
    }

    #[test]
    fn bl3359_tag_url_starts_with_https() {
        let url = tag_url_for_version("0.1.0");
        assert!(
            url.starts_with("https://"),
            "BL3359: tag URL must use https scheme"
        );
    }

    // -- Changelog parsing ------------------------------------------------

    #[test]
    fn bl3359_parse_basic_changelog() {
        let md = "\
# Changelog

## [0.2.0] - 2026-11-30
- Added feature X
- Fixed bug Y

## [0.1.0] - 2026-11-01
- Initial release
";
        let entries = parse_changelog(md);
        assert_eq!(entries.len(), 2, "BL3359: must parse two version entries");
        assert_eq!(
            entries[0].version, "0.2.0",
            "BL3359: newest version must be first"
        );
        assert_eq!(entries[1].version, "0.1.0");
    }

    #[test]
    fn bl3359_parse_preserves_body_lines() {
        let md = "\
## [0.1.0]
- Line one
- Line two
";
        let entries = parse_changelog(md);
        assert_eq!(entries.len(), 1);
        assert_eq!(
            entries[0].body_lines.len(),
            2,
            "BL3359: body lines must be preserved"
        );
        assert_eq!(entries[0].body_lines[0], "- Line one");
    }

    #[test]
    fn bl3359_parse_empty_changelog() {
        let entries = parse_changelog("");
        assert!(
            entries.is_empty(),
            "BL3359: empty input must produce no entries"
        );
    }

    #[test]
    fn bl3359_parse_no_version_headers() {
        let md = "# Just a title\nSome text without versions.\n";
        let entries = parse_changelog(md);
        assert!(
            entries.is_empty(),
            "BL3359: no version headers must produce no entries"
        );
    }

    #[test]
    fn bl3359_parse_reverses_oldest_first() {
        let md = "\
## [0.1.0]
- Old

## [0.2.0]
- New
";
        let entries = parse_changelog(md);
        assert_eq!(entries.len(), 2);
        assert_eq!(
            entries[0].version, "0.2.0",
            "BL3359: oldest-first changelog must be reversed to newest-first"
        );
    }

    #[test]
    fn bl3359_each_entry_has_valid_tag_url() {
        let md = "\
## [0.3.0]
- Third

## [0.2.0]
- Second

## [0.1.0]
- First
";
        let entries = parse_changelog(md);
        for entry in &entries {
            assert!(
                entry.tag_url.contains(&entry.version),
                "BL3359: tag URL for {} must contain version: {}",
                entry.version,
                entry.tag_url
            );
            assert!(
                entry.tag_url.starts_with("https://"),
                "BL3359: tag URL must use https"
            );
        }
    }

    // -- Scroll model -----------------------------------------------------

    #[test]
    fn bl3359_total_height_positive() {
        let md = "\
## [0.1.0]
- Line one
- Line two
- Line three
";
        let entries = parse_changelog(md);
        let h = total_content_height(&entries);
        assert!(
            h > 0,
            "BL3359: content height must be positive for non-empty changelog"
        );
    }

    #[test]
    fn bl3359_clamp_scroll_within_bounds() {
        assert_eq!(clamp_scroll(0, 1000, 500), 0);
        assert_eq!(clamp_scroll(500, 1000, 500), 500);
        assert_eq!(
            clamp_scroll(600, 1000, 500),
            500,
            "BL3359: scroll must clamp to max (content - viewport)"
        );
        assert_eq!(
            clamp_scroll(-10, 1000, 500),
            0,
            "BL3359: negative scroll must clamp to 0"
        );
    }

    #[test]
    fn bl3359_clamp_scroll_short_content() {
        assert_eq!(
            clamp_scroll(100, 200, 500),
            0,
            "BL3359: when content fits viewport, scroll must be 0"
        );
    }

    // -- Integration: full lifecycle --------------------------------------

    #[test]
    fn bl3359_full_lifecycle_parse_and_scroll() {
        let md = "\
# Sankasi OS Changelog

## [0.3.0] - 2026-11-30
### Added
- New help app changelog topic
- Switch user on lock screen

### Fixed
- Display flickering on HiDPI

## [0.2.0] - 2026-11-15
### Added
- Dark mode support

## [0.1.0] - 2026-11-01
- Initial release
";
        // Step 1: Parse changelog.
        let entries = parse_changelog(md);
        assert_eq!(entries.len(), 3, "BL3359: must find all three versions");

        // Step 2: Verify newest-first ordering.
        assert_eq!(
            entries[0].version, "0.3.0",
            "BL3359: first entry must be newest version"
        );
        assert_eq!(entries[2].version, "0.1.0");

        // Step 3: Verify tag URLs.
        assert!(entries[0].tag_url.ends_with("/v0.3.0"));
        assert!(entries[1].tag_url.ends_with("/v0.2.0"));
        assert!(entries[2].tag_url.ends_with("/v0.1.0"));

        // Step 4: Verify body content preserved.
        assert!(
            !entries[0].body_lines.is_empty(),
            "BL3359: version entry must have body content"
        );

        // Step 5: Scroll model works.
        let height = total_content_height(&entries);
        assert!(
            height > 100,
            "BL3359: multi-version changelog must have substantial height"
        );
        let clamped = clamp_scroll(height, height, 400);
        assert!(clamped >= 0, "BL3359: scroll offset must be non-negative");
    }
}
