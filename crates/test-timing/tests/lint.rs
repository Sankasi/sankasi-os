//! BL2102: a lint over the Files, Settings and compositor test sources. A test file that starts a child process must not wait on
//! a literal `Duration::from_secs(N)` or `from_millis(N)` deadline: it goes through `sankasi_test_timing::scaled` so a slow
//! machine can stretch it with `SK_TEST_TIMEOUT_SCALE`. The failure lists every remaining one by file and line.
use std::path::{Path, PathBuf};

fn has_child(text: &str) -> bool {
    text.contains("Command::new(") || text.contains("current_exe()") || text.contains(".spawn()")
}

fn literal_deadline(line: &str) -> bool {
    let l = line.trim_start();
    if l.starts_with("//") || line.contains("scaled(") || line.contains("thread::sleep(") {
        return false;
    }
    let has_literal = ["Duration::from_secs(", "Duration::from_millis("].iter().any(|p| {
        line.match_indices(p).any(|(i, _)| {
            let rest = &line[i + p.len()..];
            let digits: String = rest.chars().take_while(|c| c.is_ascii_digit() || *c == '_' || *c == ' ').collect();
            !digits.trim().is_empty() && rest[digits.len()..].starts_with(')')
        })
    });
    let lower = line.to_lowercase();
    has_literal && ["deadline", "timeout", "instant::now() +", "instant::now()+", "wait", "until", "within", ".elapsed() <"].iter().any(|k| lower.contains(k))
}

/// (line number, text) of every fixed deadline in a child-process test file.
fn scan(text: &str) -> Vec<(usize, String)> {
    if !has_child(text) {
        return Vec::new();
    }
    text.lines().enumerate().filter(|(_, l)| literal_deadline(l)).map(|(i, l)| (i + 1, l.trim().to_string())).collect()
}

fn test_sources(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() {
            test_sources(&p, out);
        } else if p.extension().is_some_and(|x| x == "rs") {
            let name = p.file_name().unwrap().to_string_lossy().into_owned();
            if name.contains("test") || p.components().any(|c| c.as_os_str() == "tests") {
                out.push(p);
            }
        }
    }
}

#[test]
fn bl2102_a_fixture_with_a_fixed_child_deadline_fails_naming_the_line_and_a_scaled_one_passes() {
    let bad = "let child = Command::new(exe).spawn().unwrap();\nlet deadline = Instant::now() + Duration::from_secs(4);\nstd::thread::sleep(Duration::from_millis(10));\n";
    assert_eq!(scan(bad), [(2, "let deadline = Instant::now() + Duration::from_secs(4);".to_string())]);
    let good = "let child = Command::new(exe).spawn().unwrap();\nlet deadline = Instant::now() + sankasi_test_timing::scaled(Duration::from_secs(4));\n";
    assert!(scan(good).is_empty());
    // a file that starts no child is not this lint's business
    assert!(scan("let deadline = Instant::now() + Duration::from_secs(4);\n").is_empty());
    // millisecond literals, a timeout argument and a wait loop count too
    assert_eq!(scan("Command::new(x);\nrx.recv_timeout(Duration::from_millis(500));\n").len(), 1);
    assert_eq!(scan("Command::new(x);\nwhile t.elapsed() < Duration::from_secs(1) {}\n").len(), 1);
}

#[test]
fn bl2102_no_child_process_test_in_files_settings_or_the_compositor_waits_on_a_fixed_deadline() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    for d in ["apps/files/src", "apps/settings/src", "compositor/src"] {
        test_sources(&root.join(d), &mut files);
    }
    assert!(files.len() > 50, "the scan found the test sources ({})", files.len());
    let mut remaining = Vec::new();
    for f in &files {
        let text = std::fs::read_to_string(f).unwrap_or_default();
        for (n, l) in scan(&text) {
            remaining.push(format!("{}:{n}: {l}", f.strip_prefix(&root).unwrap().display()));
        }
    }
    assert!(remaining.is_empty(), "fixed deadlines in child-process tests (wrap in sankasi_test_timing::scaled):\n{}", remaining.join("\n"));
}
