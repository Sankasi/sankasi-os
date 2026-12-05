//! Lint: no user-visible string literal may contain the old company name "Sankasi"
//! or the assistant's former name. Internal identifiers (crate names,
//! paths, env vars, D-Bus names) are tracked separately in docs/rename-plan.md
//! and are not renamed in this pass.
//!
//! This test scans every `.rs` source file under `compositor/src/` and
//! `crates/*/src/` for string literals that would be shown to a person. It
//! allows internal identifiers (paths, protocol names, crate references) but
//! rejects any literal that contains "Sankasi" or the former assistant name outside those
//! contexts.

use std::path::Path;

/// Patterns that identify *internal* uses of the old name — paths, protocol
/// strings, crate references, env-var lookups. These are allowed because they
/// are not user-visible and are tracked in docs/rename-plan.md.
const INTERNAL_PATTERNS: &[&str] = &[
    "com.ciyora.",
    "ciyora_",
    "/ciyora/",
    "ciyora-",
    ".ciyora.",
    "protocols/ciyora",
    "crates/ciyora",
    "join(\"ciyora\")",
    ".join(\"ciyora\")",
    "from(\"ciyora\")",
    "\"ciyora/",
    "\"/ciyora",
    "CIYORA_",
    "env.*CIYORA",
    "var.*CIYORA",
    "name = \"ciyora",
    "Com.Ciyora.",
    "ciyora.theme.",
    "ciyora.shell",
    // Test-only sentinel: the existing lint in theme.rs that asserts the
    // assistant_name field does *not* contain "Ask Sankasi". The assertion
    // message itself mentions the forbidden string so it can diagnose failures.
    "must not contain 'Ask Ciyora'",
    "must not contain \\\"Ask Ciyora\\\"",
];

fn is_internal(line: &str) -> bool {
    INTERNAL_PATTERNS.iter().any(|p| line.contains(p))
}

fn scan_dir(dir: &Path, violations: &mut Vec<String>) {
    if !dir.exists() {
        return;
    }
    for entry in std::fs::read_dir(dir).unwrap_or_else(|e| panic!("read_dir {dir:?}: {e}")) {
        let entry = entry.unwrap();
        let path = entry.path();
        if path.is_dir() {
            let file_name = entry.file_name();
            let name = file_name.to_string_lossy();
            if name == "target" || name == ".git" {
                continue;
            }
            scan_dir(&path, violations);
        } else if path.extension().map(|e| e == "rs").unwrap_or(false) {
            scan_file(&path, violations);
        }
    }
}

fn scan_file(path: &Path, violations: &mut Vec<String>) {
    let contents = std::fs::read_to_string(path)
        .unwrap_or_else(|e| panic!("read {path:?}: {e}"));
    for (i, line) in contents.lines().enumerate() {
        // Skip comment-only lines (doc comments included).
        let trimmed = line.trim_start();
        if trimmed.starts_with("//") || trimmed.starts_with("/*") || trimmed.starts_with('*') {
            continue;
        }
        if is_internal(line) {
            continue;
        }
        let lower = line.to_lowercase();
        if lower.contains("\"ciyora") || lower.contains("'ciyora") || lower.contains(concat!("\"ask ci", "ya")) || lower.contains(concat!("'ask ci", "ya")) {
            violations.push(format!(
                "{}:{}: {}",
                path.display(),
                i + 1,
                line.trim()
            ));
        }
    }
}

#[test]
fn no_user_visible_former_names_in_strings() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut violations = Vec::new();

    // Scan compositor source.
    scan_dir(&root.join("compositor/src"), &mut violations);

    // Scan platform crates that ship user-visible strings.
    for krate in &[
        "permissions",
        "theme-service",
        "installed",
        "signing-core",
        "trust",
        "secstore",
        "motion",
        "tessera",
        "pane",
        "prewarm",
        "caller-identity",
        "system-objects",
        "sankasi-ui",
    ] {
        scan_dir(&root.join("crates").join(krate).join("src"), &mut violations);
    }

    assert!(
        violations.is_empty(),
        "user-visible string(s) still contain 'Ciyora' or the former assistant name. \
         Update the text or add an exception to INTERNAL_PATTERNS if it is truly internal.\n{}",
        violations.join("\n")
    );
}
/// The former company names must not come back anywhere in the shipped sources: not in strings, not in comments,
/// not in identifiers. The publisher is "the Sankasi OS Project". (image/build-live.sh and
/// image/tests/test-brand-symbol.sh name legacy file names on purpose and are not scanned.)
#[test]
fn no_former_company_names_in_sources() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    // spelled in pieces so this file itself never contains the names (the public export is grepped for them)
    let banned = [concat!("thos", "hini"), concat!("ci", "yex")];
    let mut hits = Vec::new();
    fn walk(dir: &Path, banned: &[&str], hits: &mut Vec<String>) {
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        for entry in rd.flatten() {
            let p = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            if p.is_dir() {
                if name != "target" && name != ".git" && name != "third_party" {
                    walk(&p, banned, hits);
                }
            } else if matches!(p.extension().and_then(|e| e.to_str()), Some("rs" | "json" | "toml" | "pot" | "desktop" | "xml")) {
                let Ok(text) = std::fs::read_to_string(&p) else { continue };
                for (i, line) in text.lines().enumerate() {
                    let lower = line.to_lowercase();
                    if banned.iter().any(|b| lower.contains(b)) {
                        hits.push(format!("{}:{}: {}", p.display(), i + 1, line.trim()));
                    }
                }
            }
        }
    }
    for dir in ["compositor/src", "compositor/tests", "apps", "crates", "shell"] {
        walk(&root.join(dir), &banned, &mut hits);
    }
    assert!(hits.is_empty(), "former company names in sources:\n{}", hits.join("\n"));
}

/// The assistant is Ask Sankasi (package sankasi-assistant, org.sankasi.Assistant1). Its earlier name, a word close to a
/// company name, must not come back: not in strings, comments, identifiers, file names or keys, in any case, as a word or
/// a part of a compound (`AskX`, `x_backend`, `X1`). Longer words that merely start with the same letters are not hits.
/// Only crates/sankasi-env/src/legacy.rs names it, for settings saved before the rename.
fn former_assistant_name_in(line: &str) -> bool {
    let name = concat!("ci", "ya");
    let lower = line.to_ascii_lowercase();
    let b = line.as_bytes();
    let mut from = 0;
    while let Some(i) = lower[from..].find(name).map(|i| i + from) {
        let prev = if i == 0 { None } else { Some(b[i - 1]) };
        let next = b.get(i + name.len()).copied();
        let ends_word = !next.is_some_and(|c| c.is_ascii_lowercase());
        let starts_word = match prev {
            None => true,
            Some(p) if !p.is_ascii_alphabetic() => true,
            Some(p) => p.is_ascii_lowercase() && b[i] == b'C', // camel case: AskX
        };
        if ends_word && starts_word {
            return true;
        }
        from = i + 1;
    }
    false
}

#[test]
fn the_former_assistant_name_matcher_finds_words_and_compounds_only() {
    let n = concat!("Ci", "ya");
    let l = n.to_lowercase();
    for hit in [format!("Ask {n}"), format!("sankasi_{l}"), format!("Ask{n}Rise"), format!("{}_MODEL", l.to_uppercase()), format!("org.sankasi.{n}1"), format!("\"{l}\"")] {
        assert!(former_assistant_name_in(&hit), "{hit}");
    }
    for miss in [format!("{l}ora"), format!("{n}ra"), "assistant".to_string(), format!("fake{l}")] {
        assert!(!former_assistant_name_in(&miss), "{miss}");
    }
}

#[test]
fn no_former_assistant_name_in_sources() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let legacy = root.join("crates/sankasi-env/src/legacy.rs");
    let mut hits = Vec::new();
    fn walk(dir: &Path, legacy: &Path, hits: &mut Vec<String>) {
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        for entry in rd.flatten() {
            let p = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            if former_assistant_name_in(&name) {
                hits.push(format!("{} (file name)", p.display()));
            }
            if p.is_dir() {
                if name != "target" && name != ".git" && name != "third_party" {
                    walk(&p, legacy, hits);
                }
            } else if p != legacy
                && matches!(p.extension().and_then(|e| e.to_str()), Some("rs" | "json" | "toml" | "pot" | "po" | "desktop" | "xml" | "service" | "sh" | "py"))
            {
                let Ok(text) = std::fs::read_to_string(&p) else { continue };
                for (i, line) in text.lines().enumerate() {
                    if former_assistant_name_in(line) {
                        hits.push(format!("{}:{}: {}", p.display(), i + 1, line.trim()));
                    }
                }
            }
        }
    }
    for dir in ["compositor/src", "compositor/tests", "apps", "crates", "shell", "design"] {
        walk(&root.join(dir), &legacy, &mut hits);
    }
    assert!(hits.is_empty(), "the assistant's former name in sources (it is Ask Sankasi now):\n{}", hits.join("\n"));
}
