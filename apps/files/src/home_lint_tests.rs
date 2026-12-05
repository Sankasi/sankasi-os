//! BL2449: a test that spawns a client of ours (the bar, Settings, the notification daemon, the autologin helper...) gives it its
//! own HOME and XDG_CONFIG_HOME. Themes, desktop.json and the look file are read from them, so a test without them wears (and can
//! overwrite) the build host user's real ones: bl2274 left `theme_mode: light` in the real ~/.config/sankasi/desktop.json and
//! bl1378 then failed on every host until someone noticed. This reads the sources of the real-bar, Settings and session tests and
//! fails on a file that spawns a client without setting both (as `set_var("K", ..)`, `.env("K", ..)` or a `("K", value)` pair).

use std::path::{Path, PathBuf};

const DIRS: [&str; 6] = [
    "shell/top-bar-native/tests",
    "apps/settings/tests",
    "apps/notifications/tests",
    "apps/update-checker/tests",
    "apps/store/tests",
    "apps/desktop/tests",
];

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

/// Whether `src` spawns one of our binaries (a cargo-built client) or Settings from the target directory.
fn spawns_a_client(src: &str) -> bool {
    src.contains("CARGO_BIN_EXE_") || src.contains("settings_bin()")
}

/// Whether `src` sets `key` for a process: `set_var("KEY", ..)`, `.env("KEY", ..)` or a `("KEY", value)` pair.
fn sets(src: &str, key: &str) -> bool {
    let needle = format!("\"{key}\"");
    let mut from = 0;
    while let Some(i) = src[from..].find(&needle) {
        let at = from + i;
        from = at + needle.len();
        let after = src[from..].trim_start();
        let before = src[..at].trim_end();
        if after.starts_with(',') && before.ends_with('(') {
            return true;
        }
    }
    false
}

/// The variables of `HOME` and `XDG_CONFIG_HOME` that `src` leaves unset although it spawns a client (empty when it is fine).
fn missing(src: &str) -> Vec<&'static str> {
    if !spawns_a_client(src) {
        return Vec::new();
    }
    ["HOME", "XDG_CONFIG_HOME"].into_iter().filter(|k| !sets(src, k)).collect()
}

#[test]
fn every_test_that_spawns_a_client_sets_its_own_home_and_xdg_config_home() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    for d in DIRS {
        rs_files(&root.join(d), &mut files);
    }
    assert!(files.len() > 30, "the lint found only {} test files: the directories moved?", files.len());
    let mut bad = Vec::new();
    for f in &files {
        let src = std::fs::read_to_string(f).unwrap_or_default();
        let m = missing(&src);
        if !m.is_empty() {
            bad.push(format!("{} does not set {}", f.strip_prefix(&root).unwrap_or(f).display(), m.join(" and ")));
        }
    }
    assert!(bad.is_empty(), "a client spawned with the real HOME reads and writes the host user's config:\n{}", bad.join("\n"));
}

#[test]
fn the_lint_itself_finds_what_it_should_and_ignores_what_it_should() {
    let spawns = "let c = Command::new(env!(\"CARGO_BIN_EXE_sankasi-top-bar\"));";
    assert_eq!(missing(spawns), ["HOME", "XDG_CONFIG_HOME"], "a spawn with nothing set");
    let only_xdg = format!("{spawns} c.env(\"XDG_CONFIG_HOME\", p);");
    assert_eq!(missing(&only_xdg), ["HOME"], "the bl2130 and bl1378 shape");
    let pairs = format!("{spawns} for (k, v) in [(\"HOME\", a), (\"XDG_CONFIG_HOME\", b)] {{}}");
    assert!(missing(&pairs).is_empty(), "pairs count");
    let method = format!("{spawns} c.env(\"HOME\", a).env(\"XDG_CONFIG_HOME\", b);");
    assert!(missing(&method).is_empty(), ".env counts");
    let list_only = format!("{spawns} let keys = [\"HOME\", \"XDG_CONFIG_HOME\"];");
    assert_eq!(missing(&list_only), ["HOME", "XDG_CONFIG_HOME"], "naming the variables in a list to restore is not setting them");
    assert!(missing("fn plain() {}").is_empty(), "a file that spawns nothing of ours is not linted");
}
