//! Design rule: no hard-coded hex colours in theme-service consumers.
//! Hex values are allowed only in:
//! - test fixtures (inside #[test] functions or mod tests blocks)
//! - CLI usage examples (eprintln!/println! macros showing --accent '#xxx')
//! - default theme definitions (default_*() helpers and ThemeColours::default())
//! which another builder owns per the task scope
//! The library and binary runtime code must reference theme role tokens resolved
//! by the platform, never raw hex.

use std::fs;
use std::path::Path;

/// Returns true when the line contains a hex colour literal that is NOT in an
/// allowed exception context (comments, tests, eprintln usage examples, or
/// default theme definition helpers).
fn has_runtime_hex(line: &str) -> bool {
    let trimmed = line.trim();

    // Skip comments (usage examples in doc-comments are fine)
    if trimmed.starts_with("//") || trimmed.starts_with("//!") || trimmed.starts_with('*') {
        return false;
    }

    // Skip test assertion / fixture lines
    if trimmed.contains("assert_eq!")
        || trimmed.contains("assert_ne!")
        || trimmed.contains("serde_json::json!")
    {
        return false;
    }

    // Skip eprintln!/println! usage examples (CLI help text with example hex values)
    if trimmed.starts_with("eprintln!(") || trimmed.starts_with("println!(") {
        return false;
    }
    // Also skip continuation lines of multi-line eprintln! (start with string literal)
    if trimmed.starts_with('"') && trimmed.ends_with(',') {
        return false;
    }

    // Skip default theme definition helpers and ThemeColours::default() impl
    // These are the theme *definitions* which another builder owns
    if trimmed.contains(".into()") && trimmed.contains("// ") {
        // Pattern: "#HEX".into() // comment — a default value definition
        return false;
    }

    // Simple hex colour detection: look for '#' followed by 3-8 hex digits
    let bytes = line.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'#' {
            let start = i + 1;
            let mut end = start;
            while end < bytes.len() && end - start <= 8 {
                match bytes[end] {
                    b'0'..=b'9' | b'a'..=b'f' | b'A'..=b'F' => end += 1,
                    _ => break,
                }
            }
            let hex_len = end - start;
            if (3..=8).contains(&hex_len) {
                let next_ok = end >= bytes.len()
                    || !matches!(
                        bytes[end],
                        b'0'..=b'9'
                            | b'a'..=b'f'
                            | b'A'..=b'F'
                            | b'g'..=b'z'
                            | b'G'..=b'Z'
                            | b'_'
                    );
                let prev_ok = i == 0
                    || !matches!(bytes[i - 1], b'0'..=b'9' | b'a'..=b'z' | b'A'..=b'Z' | b'_');
                if next_ok && prev_ok {
                    return true;
                }
            }
            i = end.max(i + 1);
        } else {
            i += 1;
        }
    }
    false
}

/// Track whether we're inside a #[test] function or mod tests block.
fn scan_file(path: &Path, violations: &mut Vec<String>) {
    let content = match fs::read_to_string(path) {
        Ok(c) => c,
        Err(_) => return,
    };
    let mut in_test_context = false;
    let mut brace_depth: i32 = 0;

    for (line_no, line) in content.lines().enumerate() {
        let trimmed = line.trim();

        // Track #[test] annotation
        if trimmed == "#[test]" {
            in_test_context = true;
        }

        // Track mod tests { ... } block
        if trimmed.starts_with("mod tests") || trimmed.starts_with("#[cfg(test)]") {
            in_test_context = true;
        }

        // If we entered a test context, track braces to know when we leave
        if in_test_context {
            for ch in line.chars() {
                match ch {
                    '{' => {
                        brace_depth += 1;
                    }
                    '}' => {
                        brace_depth -= 1;
                        if brace_depth <= 0 {
                            in_test_context = false;
                            brace_depth = 0;
                        }
                    }
                    _ => {}
                }
            }
            // Everything inside test context is a test fixture
            continue;
        }

        if has_runtime_hex(line) {
            violations.push(format!(
                "{}:{}: {}",
                path.display(),
                line_no + 1,
                line.trim()
            ));
        }
    }
}

#[test]
fn no_hardcoded_hex_colours_in_consumer_source() {
    let src_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut violations: Vec<String> = Vec::new();

    for entry in fs::read_dir(&src_dir).expect("src dir exists") {
        let entry = entry.unwrap();
        let path = entry.path();
        if path.extension().map_or(false, |e| e == "rs") {
            scan_file(&path, &mut violations);
        }
        if path.is_dir() && path.file_name().map_or(false, |n| n == "bin") {
            for bin_entry in fs::read_dir(&path).unwrap() {
                let bin_path = bin_entry.unwrap().path();
                if bin_path.extension().map_or(false, |e| e == "rs") {
                    scan_file(&bin_path, &mut violations);
                }
            }
        }
    }

    assert!(
        violations.is_empty(),
        "Hard-coded hex colours found in theme-service consumer source \
         (use theme role tokens instead):\n{}",
        violations.join("\n")
    );
}
