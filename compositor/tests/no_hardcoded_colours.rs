//! Test: compositor/src (excluding shell/) has no hard-coded hex colours in executable code.
//!
//! Theme defaults live in theme.rs (owned by another builder); shell/ is excluded per task scope.
//! Doc comments and inline comments may mention hex values for documentation purposes.
//! This test ensures no new hard-coded colours are introduced in production code.

use std::fs;
use std::path::Path;

/// Returns true if the line is a comment (doc or inline).
fn is_comment_line(line: &str) -> bool {
    let trimmed = line.trim();
    trimmed.starts_with("///")
        || trimmed.starts_with("//")
        || trimmed.starts_with("* ")
        || trimmed.starts_with("/*")
}

/// Simple hex colour pattern: # followed by exactly 3 or 6 hex digits at a word boundary.
fn contains_hex_colour(line: &str) -> bool {
    let bytes = line.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'#' {
            // Count consecutive hex digits after #
            let start = i + 1;
            let mut hex_count = 0;
            while start + hex_count < bytes.len() {
                let c = bytes[start + hex_count];
                if c.is_ascii_hexdigit() {
                    hex_count += 1;
                } else {
                    break;
                }
            }
            // Match exactly 3 or 6 hex digits, followed by non-hex or end of string
            if hex_count == 3 || hex_count == 6 {
                let after = start + hex_count;
                if after >= bytes.len() || !bytes[after].is_ascii_hexdigit() {
                    return true;
                }
            }
            i = start + hex_count.max(1);
        } else {
            i += 1;
        }
    }
    false
}

/// Recursively collect all .rs files under a directory.
fn collect_rs_files(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.filter_map(|e| e.ok()) {
            let path = entry.path();
            if path.is_dir() {
                // Skip shell/ directory per task scope
                if path.file_name().is_some_and(|n| n == "shell") {
                    continue;
                }
                collect_rs_files(&path, out);
            } else if path.extension().is_some_and(|ext| ext == "rs") {
                out.push(path);
            }
        }
    }
}

/// Checks a single Rust file for hard-coded hex colours in non-comment lines.
/// Returns a list of (line_number, line_content) violations.
fn check_file(path: &Path) -> Vec<(usize, String)> {
    let mut violations = Vec::new();
    let content = match fs::read_to_string(path) {
        Ok(c) => c,
        Err(_) => return violations,
    };

    // Skip theme.rs (theme definitions owned by another builder)
    if path.file_name().is_some_and(|n| n == "theme.rs") {
        return violations;
    }

    // Skip test files
    let name = path.file_name().map_or("", |n| n.to_str().unwrap_or(""));
    if name.ends_with("_tests.rs") || name.starts_with("test_") {
        return violations;
    }

    for (i, line) in content.lines().enumerate() {
        if is_comment_line(line) {
            continue;
        }
        if contains_hex_colour(line) {
            violations.push((i + 1, line.to_string()));
        }
    }

    violations
}

#[test]
fn no_hardcoded_hex_colours_in_compositor_src() {
    let src_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut rs_files = Vec::new();
    collect_rs_files(&src_dir, &mut rs_files);

    let mut all_violations: Vec<(String, usize, String)> = Vec::new();

    for path in &rs_files {
        let violations = check_file(path);
        for (line_num, line_content) in violations {
            let rel_path = path
                .strip_prefix(&src_dir)
                .unwrap_or(path)
                .display()
                .to_string();
            all_violations.push((rel_path, line_num, line_content));
        }
    }

    if !all_violations.is_empty() {
        let msg: Vec<String> = all_violations
            .iter()
            .map(|(file, line, content)| format!("  {}:{}: {}", file, line, content.trim()))
            .collect();
        panic!(
            "Hard-coded hex colours found in compositor/src (excluding shell/ and theme.rs):\n{}\n\n\
             Replace with theme role tokens (window, surface, accent, text_primary, etc.).\n\
             If this is a documented exception, add it to the allow-list in this test.",
            msg.join("\n")
        );
    }
}
