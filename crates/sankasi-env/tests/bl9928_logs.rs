//! BL9928: what older builds logged of the keys is taken out at the next login, and no log line of the shell or an app names a key itself.
use std::{fs, path::{Path, PathBuf}, process::Command};

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

#[test]
fn bl9928_the_keys_older_builds_logged_are_removed_once_and_the_logs_are_private() {
    use std::os::unix::fs::PermissionsExt;
    let script = fs::read_to_string(repo().join("image/start-session.sh")).unwrap();
    let from = script.find("remove_logged_keys() {").unwrap();
    let function = &script[from..from + script[from..].find("\n}\n").unwrap() + 3];
    assert!(script.find("\nremove_logged_keys \"$LOG_DIR\"").unwrap() < script.find("exec >>\"$SESSION_LOG\"").unwrap(), "before the log is opened");
    let d = tempfile::tempdir().unwrap();
    let log = d.path().join("session.log");
    let keep = "INFO sankasi_compositor: BL265: theme reloaded\nINFO input: volume key VOLUMEUP volume=51\nthe keyboard layout changed\n";
    let keys = "\x1b[2msankasi_compositor::input\x1b[0m: input: libinput yielded keyboard key event \x1b[3mkeycode\x1b[0m=35 pressed=true\ninput: keyboard key event keycode=22\n1 pid=2 key code=49 pressed=true shift=0\n1 pid=2 key 20: its text comes as TextInput\n1 pid=2 text \"h\"\n1 pid=2 hist query \"sudo\" matches=2\n1 pid=2 search: \"h\"\nBL9701: committing 'h' to focused field\nlock: a password was submitted characters=7\n";
    fs::write(&log, format!("{keep}{keys}")).unwrap();
    fs::write(d.path().join("session.log.1"), keys).unwrap();
    let run = || assert!(Command::new("sh").args(["-ec", &format!("{function}\nremove_logged_keys \"$1\""), "sh"]).arg(d.path()).status().unwrap().success());
    run();
    assert_eq!(fs::read_to_string(&log).unwrap(), keep);
    assert_eq!(fs::read_to_string(d.path().join("session.log.1")).unwrap(), "");
    assert_eq!(fs::metadata(&log).unwrap().permissions().mode() & 0o777, 0o600);
    assert_eq!(fs::metadata(d.path()).unwrap().permissions().mode() & 0o777, 0o700);
    // once: a 64 MB log is not read again at every login
    fs::write(&log, keys).unwrap();
    run();
    assert_eq!(fs::read_to_string(&log).unwrap(), keys);
}

fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        let (p, name) = (e.path(), e.file_name().to_string_lossy().into_owned());
        if p.is_dir() {
            if name != "tests" && name != "target" {
                sources(&p, out);
            }
        } else if name.ends_with(".rs") && !name.ends_with("tests.rs") && name != "keylog.rs" {
            out.push(p);
        }
    }
}

/// The file with its test modules blanked, wherever they are (input/mod.rs has one near its top), and its line numbers kept.
fn without_tests(text: &str) -> String {
    let (mut out, mut gate, mut inside) = (String::new(), false, false);
    for line in text.lines() {
        if gate && line.starts_with("mod ") && line.ends_with('{') {
            inside = true;
        }
        gate = line.starts_with("#[cfg(test)]") || (gate && line.starts_with("#["));
        if !inside {
            out.push_str(line);
        }
        out.push('\n');
        inside &= line != "}";
    }
    out
}

/// How long the call at the start of `s` is, to its closing parenthesis (those in strings do not count).
fn call_len(s: &str) -> usize {
    let (mut depth, mut string, mut escaped) = (0, false, false);
    for (i, c) in s.char_indices() {
        match c {
            _ if escaped => escaped = false,
            '\\' if string => escaped = true,
            '"' => string = !string,
            '(' if !string => depth += 1,
            ')' if !string => {
                depth -= 1;
                if depth == 0 {
                    return i;
                }
            }
            _ => {}
        }
    }
    s.len()
}

/// A log statement may not be given a key, its text or a password's length.
#[test]
fn bl9928_no_log_statement_is_given_a_key() {
    const MACROS: [&str; 9] = ["trace!(", "debug!(", "info!(", "warn!(", "error!(", "eprintln!(", " println!(", "debug::log(", "storelog::log("];
    const KEYS: [&str; 19] = ["keycode", "keysym", "key_get_utf8", "xkb_utf8", "utf8={", "key code", "char = %", "key.label", "text = %", "pw.len", "pw.chars", "pin.chars", "text {:?}", "query {:?}", "query={:?}", "search_query", ".query,", "preedit.text", "{cmd:?}"];
    let mut files = Vec::new();
    for d in ["compositor/src", "apps", "shell", "crates"] {
        sources(&repo().join(d), &mut files);
    }
    assert!(files.len() > 300, "{}", files.len());
    let mut bad = Vec::new();
    for f in files {
        let text = fs::read_to_string(&f).unwrap();
        let text = without_tests(&text);
        for m in MACROS {
            for (at, _) in text.match_indices(m) {
                let line = text[..at].rfind('\n').map_or(0, |i| i + 1);
                if text[line..at].trim_start().starts_with("//") {
                    continue;
                }
                let end = at + call_len(&text[at..]);
                if KEYS.iter().any(|k| text[at..end].contains(k)) {
                    bad.push(format!("{}:{}: {}", f.display(), text[..at].matches('\n').count() + 1, text[at..end].lines().next().unwrap()));
                }
            }
        }
    }
    assert!(bad.is_empty(), "\n{}", bad.join("\n"));
}
