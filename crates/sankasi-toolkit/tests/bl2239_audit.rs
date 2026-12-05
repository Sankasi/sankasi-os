//! BL2239: the accent token (3.31:1 on a dark pane) is never the colour of small text: every text draw call that uses it is
//! moved to the link tokens. A source audit over apps, shell and crates; a fixture that colours a caption with the accent fails it.
use std::path::{Path, PathBuf};

/// The `draw_text...(...)` statements of `src` whose colour is the accent token (`theme.accent`, `token("accent")`), as (line, text).
fn accent_text_uses(src: &str) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(at) = src[from..].find("draw_text") {
        let start = from + at;
        from = start + 9;
        // a definition or a name that only contains the words
        let before = src[..start].chars().next_back().unwrap_or(' ');
        if before.is_alphanumeric() || before == '_' {
            continue;
        }
        let rest = &src[start..];
        let end = rest.find(';').unwrap_or(rest.len()).min(500);
        let stmt = &rest[..end];
        if stmt.starts_with("draw_text_baseline_opacity") && false {
            continue;
        }
        if !stmt.contains('(') || stmt.trim_start().starts_with("draw_text(buf: ") {
            continue;
        }
        let uses_accent = stmt.match_indices("accent").any(|(i, _)| {
            let after = stmt[i + 6..].chars().next().unwrap_or(' ');
            let pre = &stmt[..i];
            !(after.is_alphanumeric() || after == '_') && (pre.ends_with("theme.") || pre.ends_with("th.") || pre.ends_with(".") || pre.ends_with("token(\"")) && !pre.ends_with("_")
        });
        if uses_accent && !stmt.contains("accent-text-ok") {
            out.push((src[..start].matches('\n').count() + 1, stmt.lines().next().unwrap_or("").trim().to_string()));
        }
    }
    out
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        let name = p.file_name().unwrap().to_string_lossy().into_owned();
        if p.is_dir() {
            if !matches!(name.as_str(), "target" | "third_party" | "tests" | ".git" | "node_modules") {
                rust_files(&p, out);
            }
        } else if name.ends_with(".rs") && !name.contains("test") && !name.starts_with("bl") {
            out.push(p);
        }
    }
}

#[test]
fn bl2239_no_text_draw_call_colours_small_text_with_the_accent() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    for d in ["apps", "shell", "crates"] {
        rust_files(&root.join(d), &mut files);
    }
    assert!(files.len() > 200, "the audit read the workspace ({} files)", files.len());
    let mut found = Vec::new();
    for f in &files {
        let src = std::fs::read_to_string(f).unwrap_or_default();
        // unit tests inside a file are not product draw calls
        let product = src.split("#[cfg(test)]").next().unwrap_or("");
        for (line, stmt) in accent_text_uses(product) {
            found.push(format!("{}:{line}: {stmt}", f.strip_prefix(&root).unwrap().display()));
        }
    }
    assert!(found.is_empty(), "accent used as small text ({}); use text_link or text_link_on_glass:\n{}", found.len(), found.join("\n"));
}

#[test]
fn bl2239_the_audit_fails_a_fixture_that_colours_a_caption_with_the_accent() {
    let bad = "fn f() {\n    draw_text(buf, font, x, y, \"Caption\", theme.accent);\n    draw_text(buf, font, x, y, \"Caption\", theme.token(\"accent\").unwrap_or([1, 2, 3]));\n}\n";
    assert_eq!(accent_text_uses(bad).len(), 2, "{:?}", accent_text_uses(bad));
    let good = "fn f() {\n    draw_text(buf, font, x, y, \"Caption\", theme.text_link());\n    draw_text(buf, font, x, y, \"Go\", theme.accent_fg);\n    buf.fill_rect(x, y, 4, 4, theme.accent);\n}\n";
    assert!(accent_text_uses(good).is_empty(), "{:?}", accent_text_uses(good));
}
