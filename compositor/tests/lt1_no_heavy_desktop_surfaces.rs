//! LT1: the compositor build contains no Ask Sankasi panels or composer, chat sidebar, widget panel,
//! Home card or dock *desktop surface* protocol handlers. The lightweight desktop is compositor +
//! top bar + wallpaper + windows only; these heavy surfaces are separate app packages in the
//! monorepo and must not be carried into this repo.
//!
//! Two checks:
//! 1. Source scan: forbidden identifiers must not appear in compositor source code (comments and
//!    doc strings are allowed to name what was removed).
//! 2. Binary symbol scan: the release binary must not export symbols for forbidden surface handlers.

use std::process::Command;

/// Identifiers that must not appear in compositor source as code (not comments).
/// These represent heavy desktop surfaces removed from the lightweight shell.
const FORBIDDEN_SOURCE_PATTERNS: &[&str] = &[
    "chat_sidebar",
    "ChatSidebar",
    "home_card",
    "HomeCard",
    "widget_panel",
    "WidgetPanel",
    "ask_sankasi_composer",
    "AskSankasiComposer",
    "dock_surface_handler",
    "DockSurfaceHandler",
];

/// Symbols that must not appear in the release binary. These would indicate
/// compiled-in handlers for heavy desktop surfaces.
const FORBIDDEN_BINARY_SYMBOLS: &[&str] = &[
    "chat_sidebar",
    "home_card",
    "widget_panel",
    "ask_sankasi_composer",
    "dock_surface_handler",
];

/// Recursively collect all `.rs` files under `dir`.
fn collect_rs_files(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_rs_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

#[test]
fn source_has_no_heavy_desktop_surface_code() {
    let src_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    collect_rs_files(&src_dir, &mut files);

    let mut hits: Vec<String> = Vec::new();
    for path in &files {
        let Ok(text) = std::fs::read_to_string(path) else {
            continue;
        };
        for (lineno, raw_line) in text.lines().enumerate() {
            let trimmed = raw_line.trim_start();
            // Skip comment lines: documentation may name what was removed.
            if trimmed.starts_with("//") || trimmed.starts_with("/*") || trimmed.starts_with('*') {
                continue;
            }
            for pat in FORBIDDEN_SOURCE_PATTERNS {
                if raw_line.contains(pat) {
                    hits.push(format!(
                        "{}:{}: found `{}` in: {}",
                        path.display(),
                        lineno + 1,
                        pat,
                        raw_line.trim()
                    ));
                }
            }
        }
    }
    assert!(
        hits.is_empty(),
        "heavy desktop surface code found in compositor source:\n{}",
        hits.join("\n")
    );
}

#[test]
fn release_binary_has_no_heavy_desktop_surface_symbols() {
    let target_dir = std::env::var("CARGO_TARGET_DIR").unwrap_or_else(|_| {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../target")
            .to_string_lossy()
            .into_owned()
    });
    let binary = std::path::Path::new(&target_dir)
        .join("release")
        .join("sankasi-compositor");

    if !binary.exists() {
        eprintln!(
            "LT1: release binary not found at {}; skipping symbol check (run `cargo build --release -p sankasi-compositor`)",
            binary.display()
        );
        return;
    }

    let output = Command::new("nm")
        .arg("-C")
        .arg(&binary)
        .output()
        .expect("failed to run `nm` on release binary");
    let stdout = String::from_utf8_lossy(&output.stdout);

    let mut hits: Vec<String> = Vec::new();
    for sym in FORBIDDEN_BINARY_SYMBOLS {
        for line in stdout.lines() {
            if line.contains(sym) {
                hits.push(format!("symbol match for `{}`: {}", sym, line.trim()));
            }
        }
    }
    assert!(
        hits.is_empty(),
        "heavy desktop surface symbols found in release binary:\n{}",
        hits.join("\n")
    );
}