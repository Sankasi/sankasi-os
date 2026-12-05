//! BL1872: motion token audit (docs/design/fluid.md section 10 and Appendix B; review 2026-11-27-2352 P2 item 10).
//!
//! Every animation call site in the compositor and shell crates names an Appendix B token (instant, light.fade, light.settle,
//! geometry.*, direct.*, spring.load, micro.symbol, or an event of the registry) and no literal duration or spring constant
//! appears outside the token table (`crates/motion/data/motion.json`, mirrored in `design/tokens.json`). The scan reads the
//! production source (a file's code before its first `#[cfg(test)]`, and no `*test*` file or `tests` directory), finds the
//! files that animate (they call the motion system), and fails listing file and line for every literal
//! `Duration::from_*(<number>)` on an animation line and for every spring constant. The allow-list file must stay empty.

use std::path::{Path, PathBuf};

/// A file animates when it calls into the motion system.
const ANIMATES: &[&str] = &["sankasi_motion::", "windows::motion::", "Transition::", "Spring::"];
/// A line is an animation line when it speaks of animation.
const ANIMATION_WORDS: &[&str] = &["fade", "anim", "ease", "slide", "transition", "spring", "settle", "ramp", "dwell", "motion", "frame", "_ms"];

fn is_literal_duration(line: &str) -> bool {
    for ctor in ["Duration::from_millis(", "Duration::from_micros(", "Duration::from_secs(", "Duration::from_secs_f32(", "Duration::from_secs_f64(", "Duration::from_nanos("] {
        let mut rest = line;
        while let Some(i) = rest.find(ctor) {
            let after = rest[i + ctor.len()..].trim_start();
            if after.starts_with(|c: char| c.is_ascii_digit()) {
                return true;
            }
            rest = &rest[i + ctor.len()..];
        }
    }
    false
}

fn is_spring_constant(line: &str) -> bool {
    for ctor in ["Spring::new(", "Spring::classic(", "Spring::perceptual(", "Spring::outcome_first("] {
        if let Some(i) = line.find(ctor) {
            if line[i + ctor.len()..].trim_start().starts_with(|c: char| c.is_ascii_digit()) {
                return true;
            }
        }
    }
    for field in ["response", "damping", "damping_ratio", "stiffness", "bounce"] {
        for sep in [": ", " = ", ":", "="] {
            let pat = format!("{field}{sep}");
            let mut rest = line;
            while let Some(i) = rest.find(&pat) {
                let before_ok = rest[..i].chars().last().is_none_or(|c| !(c.is_alphanumeric() || c == '_'));
                if before_ok && rest[i + pat.len()..].trim_start().starts_with(|c: char| c.is_ascii_digit()) {
                    return true;
                }
                rest = &rest[i + pat.len()..];
            }
        }
    }
    false
}

/// The violations of one source text: (line number, line).
fn scan_source(src: &str) -> Vec<(usize, String)> {
    let code = src.find("#[cfg(test)]").map_or(src, |i| &src[..i]);
    if !ANIMATES.iter().any(|a| code.contains(a)) {
        return Vec::new();
    }
    code.lines()
        .enumerate()
        .filter(|(_, l)| !l.trim_start().starts_with("//"))
        .filter(|(_, l)| {
            let low = l.to_ascii_lowercase();
            (is_literal_duration(l) && ANIMATION_WORDS.iter().any(|w| low.contains(w))) || is_spring_constant(l)
        })
        .map(|(n, l)| (n + 1, l.trim().to_string()))
        .collect()
}

fn rs_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        let name = e.file_name().to_string_lossy().to_string();
        if p.is_dir() {
            if name != "tests" && name != "target" {
                rs_files(&p, out);
            }
        } else if name.ends_with(".rs") && !name.contains("test") {
            out.push(p);
        }
    }
}

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_path_buf()
}

#[test]
fn bl1872_no_literal_duration_or_spring_constant_outside_the_token_table() {
    let root = repo();
    let mut files = Vec::new();
    rs_files(&root.join("compositor/src"), &mut files);
    if let Ok(rd) = std::fs::read_dir(root.join("shell")) {
        for e in rd.flatten() {
            rs_files(&e.path().join("src"), &mut files);
        }
    }
    assert!(files.len() > 100, "the scan found the sources: {}", files.len());
    let allow: Vec<String> = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/bl1872_allowlist.txt"))
        .unwrap_or_default()
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(String::from)
        .collect();
    assert!(allow.is_empty(), "the allow-list must stay empty: {allow:?}");
    let mut bad = Vec::new();
    for f in &files {
        let Ok(src) = std::fs::read_to_string(f) else { continue };
        for (n, line) in scan_source(&src) {
            bad.push(format!("{}:{n}: {line}", f.strip_prefix(&root).unwrap_or(f).display()));
        }
    }
    assert!(bad.is_empty(), "literal durations or spring constants outside the token table (name an Appendix B token):\n{}", bad.join("\n"));
}

#[test]
fn the_scan_itself_catches_a_literal_duration_and_a_spring_constant_and_ignores_tokens_and_tests() {
    let animating = "use sankasi_motion::plan;\nconst FADE: Duration = Duration::from_millis(150);\nlet s = Spring::new(1.0, 170.0, 26.0);\nlet fine = Duration::from_secs_f64(sankasi_motion::fluid::duration_ms(\"light.fade\") / 1000.0);\n";
    let hits = scan_source(animating);
    assert_eq!(hits.iter().map(|h| h.0).collect::<Vec<_>>(), vec![2, 3], "{hits:?}");
    // a file that does not animate, test code, and comments are not scanned
    assert!(scan_source("const T: Duration = Duration::from_millis(500); // a timeout\n").is_empty());
    assert!(scan_source("use sankasi_motion::plan;\n// Duration::from_millis(150)\n#[cfg(test)]\nmod t { const F: Duration = Duration::from_millis(150); }\n").is_empty());
    assert!(!scan_source("use sankasi_motion::plan;\nlet damping = 0.86;\n").is_empty());
}
