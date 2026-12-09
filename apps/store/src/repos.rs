// BL4845 warnings sweep: items here are test scaffolding or kept for planned use; no runtime behaviour change.
#![allow(dead_code)]
//! BL503: Repository settings — list apt sources, enable/disable, add third-party repos.
//!
//! Reads legacy `.list` files and deb822 `.sources` stanzas to produce a list of
//! configured repositories. Each source line is classified as Sankasi (signed by our key),
//! Debian (official mirrors), or ThirdParty. Enable/disable toggles comment/uncomment lines
//! in place via pkexec. Adding a third-party repo requires fingerprint confirmation.

/// A single apt source entry parsed from sources.list or sources.list.d/*.list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AptSource {
    /// The file this source was read from.
    pub file: String,
    /// Line number within the file (1-indexed).
    pub line_number: usize,
    /// The raw source line (may be commented out when disabled).
    pub raw_line: String,
    /// Whether this source is currently enabled (not commented out).
    pub enabled: bool,
    /// Classification of the source.
    pub kind: SourceKind,
}

/// Classification of an apt source.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SourceKind {
    /// Sankasi OS official repository (signed by our release key).
    Sankasi,
    /// Debian official mirror.
    Debian,
    /// Third-party or unknown origin.
    ThirdParty,
}

/// Parse a single sources.list line into an `AptSource`.
/// Returns `None` for blank lines and pure comments that are not disabled deb lines.
pub fn parse_source_line(file: &str, line_number: usize, line: &str) -> Option<AptSource> {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return None;
    }

    // A disabled source starts with "# " followed by deb or deb-src
    let (enabled, effective) = if trimmed.starts_with("#") {
        let rest = trimmed.trim_start_matches('#').trim();
        if rest.starts_with("deb ") || rest.starts_with("deb-src ") {
            (false, rest)
        } else {
            // Pure comment, not a disabled source line
            return None;
        }
    } else if trimmed.starts_with("deb ") || trimmed.starts_with("deb-src ") {
        (true, trimmed)
    } else {
        return None;
    };

    let kind = classify_source(effective);

    Some(AptSource {
        file: file.to_string(),
        line_number,
        raw_line: line.to_string(),
        enabled,
        kind,
    })
}

/// Classify a source line by its URL.
fn classify_source(line: &str) -> SourceKind {
    // Match the URI host, never a lookalike name in a path, query, or comment.
    let uri = line.split_whitespace().find(|part| part.starts_with("https://") || part.starts_with("http://")).unwrap_or(line);
    let host = uri.split_once("://").map(|(_, tail)| tail.split('/').next().unwrap_or("").split(':').next().unwrap_or("")).unwrap_or("").to_ascii_lowercase();
    match host.as_str() {
        "repo.sankasi.org" | "apt.sankasi.org" => SourceKind::Sankasi,
        "deb.debian.org" | "security.debian.org" | "ftp.debian.org" | "archive.debian.org" => SourceKind::Debian,
        _ => SourceKind::ThirdParty,
    }
}

/// Parse all sources from a sources.list-format text.
pub fn parse_sources_text(file: &str, text: &str) -> Vec<AptSource> {
    text.lines()
        .enumerate()
        .filter_map(|(i, line)| parse_source_line(file, i + 1, line))
        .collect()
}

/// Produce the modified file content after toggling a source's enabled state.
/// `line_number` is 1-indexed. Returns `None` if the line number is out of range.
pub fn toggle_source_in_text(original: &str, line_number: usize, enable: bool) -> Option<String> {
    let lines: Vec<&str> = original.lines().collect();
    if line_number == 0 || line_number > lines.len() {
        return None;
    }

    let idx = line_number - 1;
    let line = lines[idx];
    let new_line = if enable {
        // Uncomment: strip leading "# " or "#"
        let stripped = line.trim_start();
        if stripped.starts_with("# ") {
            &stripped[2..]
        } else if stripped.starts_with('#') {
            &stripped[1..]
        } else {
            line // already enabled
        }
    } else {
        // Comment out: prepend "# " if not already commented
        let trimmed = line.trim();
        if trimmed.starts_with('#') {
            line // already disabled
        } else {
            // We need to allocate; handle below
            ""
        }
    };

    let mut result_lines: Vec<String> = lines.iter().map(|l| l.to_string()).collect();
    if enable {
        result_lines[idx] = new_line.to_string();
    } else {
        let trimmed = lines[idx].trim();
        if !trimmed.starts_with('#') {
            result_lines[idx] = format!("# {}", trimmed);
        }
    }

    Some(result_lines.join("\n"))
}

/// Validate a third-party repo line before adding it.
/// Returns Ok(()) if the line is syntactically valid, Err with a reason otherwise.
pub fn validate_repo_line(line: &str) -> Result<(), String> {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return Err("Repository line cannot be empty".into());
    }
    if !trimmed.starts_with("deb ") && !trimmed.starts_with("deb-src ") {
        return Err("Repository line must start with 'deb ' or 'deb-src '".into());
    }
    // Must have at least: deb <url> <suite> [component...]
    let parts: Vec<&str> = trimmed.split_whitespace().collect();
    if parts.len() < 3 {
        return Err("Repository line must include type, URL, and suite".into());
    }
    // URL must look like a URL
    let url = parts[1];
    if !url.starts_with("http://") && !url.starts_with("https://") && !url.starts_with("file://") {
        return Err(format!("Repository URL must start with http://, https://, or file://: {}", url));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_enabled_deb_line() {
        let src = parse_source_line("/etc/apt/sources.list", 1, "deb https://deb.debian.org/debian trixie main").unwrap();
        assert!(src.enabled);
        assert_eq!(src.kind, SourceKind::Debian);
        assert_eq!(src.line_number, 1);
    }

    #[test]
    fn parse_disabled_deb_line() {
        let src = parse_source_line("/etc/apt/sources.list", 5, "# deb https://deb.debian.org/debian trixie contrib").unwrap();
        assert!(!src.enabled);
        assert_eq!(src.kind, SourceKind::Debian);
    }

    #[test]
    fn skip_pure_comment() {
        assert!(parse_source_line("f", 1, "# This is a comment").is_none());
        assert!(parse_source_line("f", 1, "").is_none());
        assert!(parse_source_line("f", 1, "   ").is_none());
    }

    #[test]
    fn classify_sankasi_source() {
        let src = parse_source_line("f", 1, "deb https://repo.sankasi.org/apt stable main").unwrap();
        assert_eq!(src.kind, SourceKind::Sankasi);
    }

    #[test]
    fn classify_third_party_source() {
        let src = parse_source_line("f", 1, "deb https://packages.example.com/repo focal main").unwrap();
        assert_eq!(src.kind, SourceKind::ThirdParty);
    }

    #[test]
    fn toggle_enable_uncomments_line() {
        let original = "# deb https://deb.debian.org/debian trixie main";
        let result = toggle_source_in_text(original, 1, true).unwrap();
        assert_eq!(result, "deb https://deb.debian.org/debian trixie main");
    }

    #[test]
    fn toggle_disable_comments_line() {
        let original = "deb https://deb.debian.org/debian trixie main";
        let result = toggle_source_in_text(original, 1, false).unwrap();
        assert_eq!(result, "# deb https://deb.debian.org/debian trixie main");
    }

    #[test]
    fn toggle_already_enabled_is_idempotent() {
        let original = "deb https://deb.debian.org/debian trixie main";
        let result = toggle_source_in_text(original, 1, true).unwrap();
        assert_eq!(result, original);
    }

    #[test]
    fn toggle_already_disabled_is_idempotent() {
        let original = "# deb https://deb.debian.org/debian trixie main";
        let result = toggle_source_in_text(original, 1, false).unwrap();
        assert_eq!(result, original);
    }

    #[test]
    fn toggle_out_of_range_returns_none() {
        assert!(toggle_source_in_text("deb x y", 0, true).is_none());
        assert!(toggle_source_in_text("deb x y", 2, true).is_none());
    }

    #[test]
    fn parse_multiline_sources_text() {
        let text = "\
# Sankasi OS
deb https://repo.sankasi.org/apt stable main
# Disabled debian mirror
# deb https://deb.debian.org/debian trixie contrib
deb-src https://packages.example.com/repo focal main
";
        let sources = parse_sources_text("/etc/apt/sources.list", text);
        assert_eq!(sources.len(), 3);
        assert_eq!(sources[0].kind, SourceKind::Sankasi);
        assert!(sources[0].enabled);
        assert_eq!(sources[1].kind, SourceKind::Debian);
        assert!(!sources[1].enabled);
        assert_eq!(sources[2].kind, SourceKind::ThirdParty);
        assert!(sources[2].enabled);
    }

    #[test]
    fn validate_accepts_valid_deb_line() {
        assert!(validate_repo_line("deb https://example.com/repo stable main").is_ok());
        assert!(validate_repo_line("deb-src https://example.com/repo stable main").is_ok());
    }

    #[test]
    fn validate_rejects_empty_line() {
        assert!(validate_repo_line("").is_err());
        assert!(validate_repo_line("   ").is_err());
    }

    #[test]
    fn validate_rejects_missing_prefix() {
        assert!(validate_repo_line("rpm https://example.com/repo stable main").is_err());
    }

    #[test]
    fn validate_rejects_too_few_fields() {
        assert!(validate_repo_line("deb https://example.com").is_err());
    }

    #[test]
    fn validate_rejects_non_url() {
        assert!(validate_repo_line("deb ftp://example.com/repo stable main").is_err());
    }
}
/// Read both legacy apt lines and deb822 stanzas (the image's signed Sankasi source).
pub fn list_sources(apt: &std::path::Path) -> Result<Vec<AptSource>, String> {
    let mut files = Vec::new();
    if apt.join("sources.list").exists() {
        files.push(apt.join("sources.list"));
    }
    if apt.join("sources.list.d").exists() {
        for entry in std::fs::read_dir(apt.join("sources.list.d")).map_err(|e| e.to_string())? {
            let path = entry.map_err(|e| e.to_string())?.path();
            if path
                .extension()
                .is_some_and(|e| e == "list" || e == "sources")
            {
                files.push(path);
            }
        }
    }
    files.sort();
    let mut result = Vec::new();
    for path in files {
        let text =
            std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let name = path.file_name().unwrap().to_string_lossy();
        if path.extension().is_some_and(|e| e == "sources") {
            let mut line_number = 1;
            for paragraph in text.split("\n\n") {
                let leading = paragraph.len() - paragraph.trim_start_matches('\n').len();
                let stanza = paragraph.trim_start_matches('\n');
                let field = |key: &str| {
                    stanza.lines().find_map(|l| {
                        l.split_once(':')
                            .filter(|(k, _)| k.eq_ignore_ascii_case(key))
                            .map(|(_, v)| v.trim())
                    })
                };
                if field("Types")
                    .is_some_and(|t| t.split_whitespace().any(|v| v == "deb" || v == "deb-src"))
                {
                    let uri = field("URIs").unwrap_or("");
                    let kind = if field("Signed-By")
                        == Some("/usr/share/keyrings/sankasi-archive-keyring.gpg")
                    {
                        SourceKind::Sankasi
                    } else {
                        classify_source(uri)
                    };
                    result.push(AptSource {
                        file: name.to_string(),
                        line_number: line_number + leading,
                        raw_line: stanza.trim_end_matches('\n').into(),
                        enabled: field("Enabled").is_none_or(|v| !v.eq_ignore_ascii_case("no")),
                        kind,
                    });
                }
                line_number += paragraph.bytes().filter(|b| *b == b'\n').count() + 2;
            }
        } else {
            result.extend(parse_sources_text(&name, &text));
        }
    }
    Ok(result)
}

/// The fixed helper receives data on stdin, never shell code or user-controlled paths in argv.
pub fn request_at(
    helper: &std::path::Path,
    pkexec: &std::path::Path,
    request: &serde_json::Value,
) -> Result<String, String> {
    use std::io::Write;
    use std::process::{Command, Stdio};
    let mut command = if request["op"] == "inspect" {
        Command::new(helper)
    } else {
        let mut c = Command::new(pkexec);
        c.arg(helper);
        c
    };
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    child
        .stdin
        .take()
        .ok_or("Helper input unavailable")?
        .write_all(&serde_json::to_vec(request).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    let output = child.wait_with_output().map_err(|e| e.to_string())?;
    let reply: serde_json::Value = serde_json::from_slice(&output.stdout)
        .map_err(|_| "Authentication cancelled or repository helper unavailable")?;
    if output.status.success() {
        reply["ok"]
            .as_str()
            .map(str::to_string)
            .ok_or("Invalid repository response".into())
    } else {
        Err(reply["error"]
            .as_str()
            .unwrap_or("Authentication cancelled or repository change failed")
            .into())
    }
}

pub fn request(request: &serde_json::Value) -> Result<String, String> {
    request_at(
        std::path::Path::new("/usr/libexec/sankasi-repo-helper"),
        std::path::Path::new("/usr/bin/pkexec"),
        request,
    )
}
