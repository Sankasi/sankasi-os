//! Debian changelog parser for the "What's new" section (BL11).
//!
//! Parses the standard debian/changelog format used by dpkg-source:
//!
//! ```text
//! package (version) distribution; urgency=low
//!
//!   * Change entry one
//!   * Change entry two
//!
//!  -- Maintainer Name <email>  Mon, 01 Jan 2024 00:00:00 +0000
//! ```
//!
//! Each block is one release. We extract version, date, and bullet-point
//! change lines. Malformed blocks are skipped rather than causing panics.

/// A single parsed changelog entry (one release).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChangelogEntry {
    pub version: String,
    pub date: String,
    pub changes: Vec<String>,
}

/// Parse a debian/changelog text into entries, newest first.
///
/// Returns an empty vec on empty or wholly-malformed input — never panics.
pub fn parse_debian_changelog(text: &str) -> Vec<ChangelogEntry> {
    let mut entries = Vec::new();
    let mut current_version: Option<String> = None;
    let mut current_date = String::new();
    let mut current_changes: Vec<String> = Vec::new();

    for line in text.lines() {
        // Header line: "package (version) dist; urgency=..."
        if let Some(ver) = parse_header_version(line) {
            // Flush previous entry if any.
            if let Some(v) = current_version.take() {
                if !current_changes.is_empty() {
                    entries.push(ChangelogEntry {
                        version: v,
                        date: std::mem::take(&mut current_date),
                        changes: std::mem::take(&mut current_changes),
                    });
                }
            }
            current_version = Some(ver);
            continue;
        }

        // Trailer line: " -- Name <email>  Date"
        if line.trim_start().starts_with("-- ") {
            current_date = extract_trailer_date(line);
            // Entry is complete; will be flushed on next header or EOF.
            continue;
        }

        // Bullet change line: "  * something" or "  - something"
        let trimmed = line.trim_start();
        if let Some(rest) = trimmed.strip_prefix("* ")
            .or_else(|| trimmed.strip_prefix("- "))
        {
            if current_version.is_some() && !rest.is_empty() {
                current_changes.push(rest.to_string());
            }
        }
    }

    // Flush last entry.
    if let Some(v) = current_version {
        if !current_changes.is_empty() {
            entries.push(ChangelogEntry {
                version: v,
                date: current_date,
                changes: current_changes,
            });
        }
    }

    entries
}

/// Extract the version string from a debian changelog header line.
///
/// Format: `package (version) distribution; urgency=...`
fn parse_header_version(line: &str) -> Option<String> {
    let open = line.find('(')?;
    let close = line[open..].find(')')?;
    let ver = &line[open + 1..open + close];
    if ver.is_empty() {
        None
    } else {
        Some(ver.to_string())
    }
}

/// Extract the date portion from a changelog trailer line.
///
/// Format: ` -- Name <email>  Day, DD Mon YYYY HH:MM:SS +ZZZZ`
fn extract_trailer_date(line: &str) -> String {
    // The date starts after the second space following ">".
    if let Some(gt) = line.find('>') {
        let after = &line[gt + 1..];
        let trimmed = after.trim_start();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    String::new()
}

/// Return a short summary string suitable for display in the Updates tab.
///
/// Joins the first N change bullets with semicolons, truncated to max_len chars.
pub fn summarize(entry: &ChangelogEntry, max_bullets: usize, max_len: usize) -> String {
    let bullets: Vec<&str> = entry.changes.iter()
        .take(max_bullets)
        .map(|s| s.as_str())
        .collect();
    let joined = bullets.join("; ");
    // Truncate by character count, not byte count, to avoid splitting UTF-8.
    let char_count = joined.chars().count();
    if char_count <= max_len {
        joined
    } else {
        let truncated: String = joined.chars().take(max_len.saturating_sub(1)).collect();
        format!("{truncated}…")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_CHANGELOG: &str = include_str!("../tests/fixtures/debian-changelog-sample");

    #[test]
    fn parses_fixture_entries() {
        let entries = parse_debian_changelog(SAMPLE_CHANGELOG);
        assert_eq!(entries.len(), 3, "expected 3 changelog entries in fixture");
    }

    #[test]
    fn first_entry_is_newest_version() {
        let entries = parse_debian_changelog(SAMPLE_CHANGELOG);
        assert_eq!(entries[0].version, "0.1.0+202611241559.gd0bc787");
    }

    #[test]
    fn extracts_change_bullets() {
        let entries = parse_debian_changelog(SAMPLE_CHANGELOG);
        assert!(!entries[0].changes.is_empty(), "first entry must have change bullets");
        // Fixture first bullet mentions "GPG public key" — verify it was parsed.
        assert!(entries[0].changes[0].to_lowercase().contains("gpg")
            || entries[0].changes[0].to_lowercase().contains("key"),
            "first bullet should mention GPG or key: got {:?}", entries[0].changes[0]);
    }

    #[test]
    fn extracts_date_from_trailer() {
        let entries = parse_debian_changelog(SAMPLE_CHANGELOG);
        assert!(!entries[0].date.is_empty(), "date must be parsed from trailer");
        assert!(entries[0].date.contains("2026"), "date should contain year: got {:?}", entries[0].date);
    }

    #[test]
    fn empty_input_returns_empty() {
        assert!(parse_debian_changelog("").is_empty());
        assert!(parse_debian_changelog("   \n\n  ").is_empty());
    }

    #[test]
    fn malformed_input_does_not_panic() {
        // No valid headers — should return empty, not panic.
        let entries = parse_debian_changelog("this is not a changelog\nrandom text\n");
        assert!(entries.is_empty());
    }

    #[test]
    fn partial_block_without_changes_is_skipped() {
        let text = "pkg (1.0) unstable; urgency=low\n\n -- Dev <d@e>  Mon, 01 Jan 2024 00:00:00 +0000\n";
        assert!(parse_debian_changelog(text).is_empty(),
            "block with no change bullets should be skipped");
    }

    #[test]
    fn summarize_truncates_long_text() {
        let entry = ChangelogEntry {
            version: "1.0".into(),
            date: "".into(),
            changes: vec![
                "First very long change description that goes on and on".into(),
                "Second change".into(),
            ],
        };
        let s = summarize(&entry, 2, 40);
        // summarize truncates by character count (not byte count) since the
        // ellipsis '…' is multi-byte UTF-8 but one logical character.
        assert!(s.chars().count() <= 40,
            "summary must respect max_len chars: got {} chars", s.chars().count());
        assert!(s.ends_with('…'), "truncated summary must end with ellipsis");
    }

    #[test]
    fn summarize_respects_max_bullets() {
        let entry = ChangelogEntry {
            version: "1.0".into(),
            date: "".into(),
            changes: vec!["a".into(), "b".into(), "c".into(), "d".into()],
        };
        let s = summarize(&entry, 2, 200);
        assert_eq!(s, "a; b", "should only include first 2 bullets");
    }

    #[test]
    fn multiple_entries_parsed_in_order() {
        let entries = parse_debian_changelog(SAMPLE_CHANGELOG);
        // Fixture has 3 entries, newest first.
        assert!(entries.len() >= 3);
        // Versions should be distinct.
        assert_ne!(entries[0].version, entries[1].version);
        assert_ne!(entries[1].version, entries[2].version);
    }

    /// BL11 real-deb test: extract and parse the debian changelog from an
    /// actual built .deb in the release directory. When SANKASI_REAL_APPS=1
    /// this test MUST find a real deb and parse a real changelog — skipping
    /// or returning early is a failure, not a pass.
    #[test]
    fn real_deb_changelog_parses_correctly() {
        let real_apps = std::env::var("SANKASI_REAL_APPS")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false);

        let release_dir = std::path::Path::new("/srv/sankasi/release/sankasi");
        if !release_dir.is_dir() {
            if real_apps {
                panic!(
                    "SANKASI_REAL_APPS=1 but release dir {} does not exist; \
                     run image/build-deb.sh first",
                    release_dir.display()
                );
            }
            eprintln!("SKIP: release dir not found (set SANKASI_REAL_APPS=1 to require it)");
            return;
        }

        // Find the newest epoch-prefixed sankasi-core deb (it always ships a changelog).
        // Prefer 1: epoch debs over old non-epoch ones to avoid stale builds.
        let mut core_deb: Option<std::path::PathBuf> = None;
        if let Ok(entries) = std::fs::read_dir(release_dir) {
            let mut candidates: Vec<std::path::PathBuf> = entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| {
                    let n = p.file_name().unwrap_or_default().to_string_lossy();
                    n.starts_with("sankasi-core_1:") && n.ends_with("_amd64.deb")
                })
                .collect();
            // Sort by filename descending so the newest build wins.
            candidates.sort_by(|a, b| b.file_name().cmp(&a.file_name()));
            core_deb = candidates.into_iter().next();
        }

        let deb_path = match core_deb {
            Some(p) => p,
            None => {
                if real_apps {
                    panic!(
                        "SANKASI_REAL_APPS=1 but no sankasi-core_*.deb found in {}",
                        release_dir.display()
                    );
                }
                eprintln!("SKIP: no sankasi-core deb found (set SANKASI_REAL_APPS=1 to require it)");
                return;
            }
        };

        // Extract changelog.Debian.gz from the deb using ar + tar.
        let tmpdir = tempfile::tempdir().expect("failed to create tempdir");
        let extract_status = std::process::Command::new("sh")
            .arg("-c")
            .arg(format!(
                "cd '{}' && ar x '{}' && tar xf data.tar.* 2>/dev/null",
                tmpdir.path().display(),
                deb_path.display()
            ))
            .status()
            .expect("failed to run ar/tar extraction");

        // Our build ships changelog.gz; standard Debian uses changelog.Debian.gz.
        let mut changelog_gz = tmpdir.path().join("usr/share/doc/sankasi-core/changelog.gz");
        if !changelog_gz.exists() {
            changelog_gz = tmpdir.path().join("usr/share/doc/sankasi-core/changelog.Debian.gz");
        }
        if !changelog_gz.exists() {
            if real_apps {
                panic!(
                    "SANKASI_REAL_APPS=1 but no changelog found in {}; \
                     ar/tar exit status: {:?}",
                    deb_path.display(),
                    extract_status.code()
                );
            }
            eprintln!("SKIP: changelog not extracted from deb");
            return;
        }

        // Decompress gzip.
        let gz_data = std::fs::read(&changelog_gz).expect("failed to read changelog.gz");
        use std::io::Read;
        let mut decoder = flate2::read::GzDecoder::new(&gz_data[..]);
        let mut changelog_text = String::new();
        decoder
            .read_to_string(&mut changelog_text)
            .expect("failed to decompress changelog.Debian.gz");

        // Parse and verify.
        let entries = parse_debian_changelog(&changelog_text);
        assert!(
            !entries.is_empty(),
            "real deb changelog must have at least one entry; got empty parse from {}",
            deb_path.display()
        );
        assert!(
            !entries[0].version.is_empty(),
            "first entry must have a version string"
        );
        assert!(
            !entries[0].changes.is_empty(),
            "first entry must have at least one change bullet"
        );

        eprintln!(
            "OK: parsed {} entries from real deb {}, latest version={}",
            entries.len(),
            deb_path.file_name().unwrap().to_string_lossy(),
            entries[0].version
        );
    }
}