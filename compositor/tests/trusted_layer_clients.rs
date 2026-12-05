//! Every installed client that maps a layer-shell surface must be on the compositor's trusted-client allowlist
//! (`compositor/data/sankasi/trusted-shell-clients`, shipped as /usr/share/sankasi/trusted-shell-clients), or the compositor does
//! not offer it zwlr_layer_shell_v1 at all (the test machine 26 Nov: "the compositor lacks zwlr_layer_shell_v1" for sankasi-notifications, so
//! no toast ever appeared). This scans the sources of the apps and the shell for layer-surface creation and checks each one's
//! binary name against the allowlist.

use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_path_buf()
}

fn allowlist() -> Vec<String> {
    std::fs::read_to_string(root().join("compositor/data/sankasi/trusted-shell-clients"))
        .expect("the allowlist data file exists")
        .lines()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(String::from)
        .collect()
}

/// The binary name of the crate at `dir`: its `[[bin]] name`, else the package name.
fn bin_name(dir: &Path) -> Option<String> {
    let t = std::fs::read_to_string(dir.join("Cargo.toml")).ok()?;
    let name_after = |marker: &str| -> Option<String> {
        let i = t.find(marker)?;
        let line = t[i..].lines().find(|l| l.trim_start().starts_with("name"))?;
        Some(line.split('"').nth(1)?.to_string())
    };
    name_after("[[bin]]").or_else(|| name_after("[package]"))
}

fn uses_layer_shell(dir: &Path) -> bool {
    fn walk(p: &Path, found: &mut bool) {
        let Ok(rd) = std::fs::read_dir(p) else { return };
        for e in rd.flatten() {
            let path = e.path();
            if path.is_dir() {
                walk(&path, found);
            } else if path.extension().is_some_and(|x| x == "rs") {
                if let Ok(s) = std::fs::read_to_string(&path) {
                    // not tests: a test client talks to a private compositor
                    if !s.contains("#[cfg(test)]") || path.to_string_lossy().contains("/src/") {
                        if s.contains(".get_layer_surface(") || s.contains(".create_layer_surface(") {
                            *found = true;
                        }
                    }
                }
            }
        }
    }
    let mut found = false;
    walk(&dir.join("src"), &mut found);
    found
}

#[test]
fn every_layer_shell_client_is_on_the_trusted_allowlist() {
    let allow = allowlist();
    let mut checked = Vec::new();
    for parent in ["apps", "shell"] {
        let Ok(rd) = std::fs::read_dir(root().join(parent)) else { continue };
        for e in rd.flatten() {
            let dir = e.path();
            if !dir.join("Cargo.toml").exists() || !uses_layer_shell(&dir) {
                continue;
            }
            let name = bin_name(&dir).expect("a crate has a name");
            checked.push(name.clone());
            assert!(allow.contains(&name), "{name} maps a layer-shell surface but is not in trusted-shell-clients ({allow:?})");
        }
    }
    for must in ["sankasi-notifications", "sankasi-top-bar"] {
        assert!(checked.iter().any(|c| c == must), "the scan should find {must} ({checked:?})");
    }
}

#[test]
fn the_allowlist_names_the_session_services() {
    let allow = allowlist();
    for n in ["sankasi-top-bar", "sankasi-notifications", "sankasi-polkit-agent", "sankasi-greeter"] {
        assert!(allow.iter().any(|a| a == n), "{n} is trusted");
    }
}
