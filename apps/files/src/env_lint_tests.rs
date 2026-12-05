//! BL1728: test code in apps/files and apps/settings never changes the process environment (tests run in parallel
//! threads, so a process-wide `set_var` races with every other test). They use the per-thread `crate::tenv` instead.
//! This lint reads the source of both apps and fails on any `std::env::set_var` / `remove_var` inside `#[cfg(test)]`
//! code, outside the two `tenv.rs` helpers that own the escape hatch.

use std::path::{Path, PathBuf};

fn rs_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() {
            rs_files(&p, out);
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push(p);
        }
    }
}

/// Byte ranges of `#[cfg(test)]` blocks (`mod x { .. }` and `fn`/`impl` bodies) in `src`.
fn cfg_test_ranges(src: &str) -> Vec<(usize, usize)> {
    let mut ranges = Vec::new();
    let b = src.as_bytes();
    let mut from = 0;
    while let Some(i) = src[from..].find("#[cfg(test)]") {
        let start = from + i;
        from = start + 12;
        // the item that follows: up to its `{` (a block) or `;` (an out-of-line module)
        let mut j = from;
        let mut depth_paren = 0i32;
        while j < b.len() {
            match b[j] {
                b'(' => depth_paren += 1,
                b')' => depth_paren -= 1,
                b'{' if depth_paren == 0 => break,
                b';' if depth_paren == 0 => break,
                _ => {}
            }
            j += 1;
        }
        if j >= b.len() || b[j] == b';' {
            continue;
        }
        // match the braces, skipping strings, chars and comments
        let (mut depth, mut k) = (0i32, j);
        while k < b.len() {
            match b[k] {
                b'/' if b.get(k + 1) == Some(&b'/') => {
                    while k < b.len() && b[k] != b'\n' {
                        k += 1;
                    }
                    continue;
                }
                b'/' if b.get(k + 1) == Some(&b'*') => {
                    k += 2;
                    while k + 1 < b.len() && !(b[k] == b'*' && b[k + 1] == b'/') {
                        k += 1;
                    }
                    k += 2;
                    continue;
                }
                b'"' => {
                    k += 1;
                    while k < b.len() && b[k] != b'"' {
                        if b[k] == b'\\' {
                            k += 1;
                        }
                        k += 1;
                    }
                }
                b'\'' if b.get(k + 2) == Some(&b'\'') || (b.get(k + 1) == Some(&b'\\') && b.get(k + 3) == Some(&b'\'')) => {
                    k += if b[k + 1] == b'\\' { 3 } else { 2 };
                }
                b'{' => depth += 1,
                b'}' => {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                }
                _ => {}
            }
            k += 1;
        }
        ranges.push((start, k.min(b.len())));
    }
    ranges
}

/// Files that are compiled only for tests: out-of-line modules declared under `#[cfg(test)]` (with or without a
/// `#[path]` attribute), plus any file named like a test module.
fn test_only_files(all: &[PathBuf]) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for f in all {
        let Ok(src) = std::fs::read_to_string(f) else { continue };
        let dir = f.parent().unwrap();
        let lines: Vec<&str> = src.lines().collect();
        for (i, l) in lines.iter().enumerate() {
            if l.trim() != "#[cfg(test)]" {
                continue;
            }
            let mut path_attr: Option<String> = None;
            let mut j = i + 1;
            while j < lines.len() {
                let t = lines[j].trim();
                if let Some(p) = t.strip_prefix("#[path = \"").and_then(|r| r.split('"').next()) {
                    path_attr = Some(p.to_string());
                } else if t.starts_with("#[") || t.is_empty() {
                } else {
                    if let Some(rest) = t.strip_prefix("mod ").or_else(|| t.strip_prefix("pub mod ")).or_else(|| t.strip_prefix("pub(crate) mod ")) {
                        if let Some(name) = rest.strip_suffix(';') {
                            let target = match &path_attr {
                                Some(p) => dir.join(p),
                                None => {
                                    let a = dir.join(format!("{name}.rs"));
                                    if a.exists() { a } else { dir.join(name).join("mod.rs") }
                                }
                            };
                            out.push(target);
                        }
                    }
                    break;
                }
                j += 1;
            }
        }
    }
    out
}

/// (file, line) of every forbidden call in test code under `dirs`.
pub fn offenders(dirs: &[PathBuf]) -> Vec<(PathBuf, usize, String)> {
    let mut all = Vec::new();
    for d in dirs {
        rs_files(d, &mut all);
    }
    let test_files: Vec<PathBuf> = test_only_files(&all).into_iter().filter_map(|p| p.canonicalize().ok()).collect();
    let mut bad = Vec::new();
    for f in &all {
        // the helpers own the one sanctioned process-wide call
        if f.file_name().is_some_and(|n| n == "tenv.rs" || n == "env_lint_tests.rs") {
            continue;
        }
        let Ok(src) = std::fs::read_to_string(f) else { continue };
        let whole = f.canonicalize().map(|c| test_files.contains(&c)).unwrap_or(false);
        let ranges = if whole { vec![(0, src.len())] } else { cfg_test_ranges(&src) };
        for (a, z) in ranges {
            for pat in ["env::set_var(", "env::remove_var("] {
                let mut from = a;
                while let Some(i) = src[from..z.min(src.len())].find(pat) {
                    let at = from + i;
                    from = at + pat.len();
                    // `tenv::set_var(` (the per-thread helper) is the allowed spelling: `env` is the tail of a longer name
                    if src[..at].chars().next_back().is_some_and(|c| c.is_alphanumeric() || c == '_') {
                        continue;
                    }
                    let line = src[..at].matches('\n').count() + 1;
                    bad.push((f.clone(), line, pat.to_string()));
                }
            }
        }
    }
    bad
}

fn roots() -> Vec<PathBuf> {
    let files = Path::new(env!("CARGO_MANIFEST_DIR"));
    vec![files.join("src"), files.join("../settings/src")]
}

#[test]
fn no_test_code_in_files_or_settings_changes_the_process_environment() {
    let bad = offenders(&roots());
    assert!(bad.is_empty(), "tests must use crate::tenv, not the process environment (BL1728):\n{}", bad.iter().map(|(f, l, p)| format!("  {}:{l} {p}", f.display())).collect::<Vec<_>>().join("\n"));
}

#[test]
fn the_lint_itself_finds_what_it_should_and_ignores_what_it_should() {
    let d = tempfile::tempdir().unwrap();
    let src = d.path().join("src");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::write(
        src.join("lib.rs"),
        r#"
fn prod() { std::env::set_var("SANKASI_SETTINGS_URL", "x"); }
#[cfg(test)]
mod a_tests { fn t() { std::env::set_var("A", "1"); let s = "}{"; std::env::remove_var("B"); } }
#[cfg(test)]
#[path = "out_of_line.rs"]
mod out;
#[cfg(test)]
mod fine { fn t() { crate::tenv::set_var("A", "1"); } }
"#,
    )
    .unwrap();
    std::fs::write(src.join("out_of_line.rs"), "fn t() { std::env::remove_var(\"C\"); }\n").unwrap();
    let found = offenders(&[src.clone()]);
    let lines: Vec<(String, usize)> = found.iter().map(|(f, l, _)| (f.file_name().unwrap().to_string_lossy().into_owned(), *l)).collect();
    assert!(lines.contains(&("lib.rs".into(), 4)), "{lines:?}");
    assert!(lines.contains(&("out_of_line.rs".into(), 1)), "{lines:?}");
    assert!(!lines.iter().any(|(f, l)| f == "lib.rs" && (*l == 2 || *l == 9)), "production code and tenv calls are fine: {lines:?}");
    assert_eq!(found.len(), 3, "{found:?}"); // set_var A, remove_var B, out-of-line remove_var C
}
