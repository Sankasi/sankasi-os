//! BL3382: every shipped app has a valid .desktop entry that matches its binary. `desktop-file-validate` (when installed) says nothing and exits
//! 0 on every file; each has Name, Exec, Icon, Categories and StartupWMClass; Exec names a binary the packages ship; Icon is a path that exists or a
//! name the Sankasi icon theme has; StartupWMClass is the app_id the app's window really sets; and every shipped app with a window has an entry.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap()
}

/// The .desktop files of the apps and crates that are shipped (the fixtures under tests are not).
fn desktop_files() -> Vec<PathBuf> {
    let mut v = Vec::new();
    for top in ["apps", "crates"] {
        for d in std::fs::read_dir(root().join(top)).unwrap().flatten() {
            if !d.path().is_dir() {
                continue;
            }
            for f in std::fs::read_dir(d.path()).unwrap().flatten() {
                if f.path().extension().is_some_and(|e| e == "desktop") {
                    v.push(f.path());
                }
            }
        }
    }
    v.sort();
    v
}

/// The keys of the [Desktop Entry] group.
fn entry(path: &Path) -> BTreeMap<String, String> {
    let mut m = BTreeMap::new();
    let mut in_main = false;
    for l in std::fs::read_to_string(path).unwrap().lines() {
        if l.starts_with('[') {
            in_main = l == "[Desktop Entry]";
        } else if in_main {
            if let Some((k, v)) = l.split_once('=') {
                m.insert(k.trim().to_string(), v.trim().to_string());
            }
        }
    }
    m
}

/// The binaries the unified package installs (RUNTIME_BINS), plus the ones packaged on their own.
fn shipped_bins() -> Vec<String> {
    let script = std::fs::read_to_string(root().join("image/build-unified-deb.sh")).unwrap();
    let start = script.find("RUNTIME_BINS=(").expect("RUNTIME_BINS");
    let body = &script[start + "RUNTIME_BINS=(".len()..];
    let mut v: Vec<String> = body[..body.find(')').unwrap()].lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty() && !l.starts_with('#')).collect();
    // sankasi-text is its own package (image/build-deb.sh, BL1793)
    v.push("sankasi-text".into());
    v
}

fn rust_sources(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        let name = p.file_name().unwrap().to_string_lossy().to_string();
        if p.is_dir() {
            if name != "target" && name != "tests" && name != "fixtures" {
                rust_sources(&p, out);
            }
        } else if name.ends_with(".rs") && !name.contains("test") {
            out.push(p);
        }
    }
}

/// Every `app_id: "x".into()` the apps' windows set, with the app directory.
fn window_app_ids() -> Vec<(String, PathBuf)> {
    let mut srcs = Vec::new();
    rust_sources(&root().join("apps"), &mut srcs);
    rust_sources(&root().join("crates/sankasi-music"), &mut srcs);
    let mut v = Vec::new();
    for p in srcs {
        let text = std::fs::read_to_string(&p).unwrap_or_default();
        let mut rest = text.as_str();
        while let Some(at) = rest.find("app_id: \"") {
            rest = &rest[at + 9..];
            if let Some(end) = rest.find('"') {
                let id = &rest[..end];
                if rest[end..].starts_with("\".into()") && id.starts_with("sankasi-") {
                    v.push((id.to_string(), p.clone()));
                }
            }
        }
    }
    v
}

fn icon_exists(name: &str) -> bool {
    if name.starts_with('/') {
        return Path::new(name).exists();
    }
    let r = root();
    for theme in std::fs::read_dir(r.join("design/icon-theme")).into_iter().flatten().flatten() {
        let mut stack = vec![theme.path()];
        while let Some(d) = stack.pop() {
            for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
                let p = e.path();
                if p.is_dir() {
                    stack.push(p);
                } else if p.file_stem().is_some_and(|s| s == name) && p.extension().is_some_and(|x| x == "svg" || x == "png") {
                    return true;
                }
            }
        }
    }
    r.join("design/icons/apps").join(format!("{name}.svg")).exists()
}

#[test]
fn desktop_file_validate_says_nothing_about_any_entry() {
    let ok = std::process::Command::new("desktop-file-validate").arg("--help").output().is_ok();
    if !ok {
        eprintln!("desktop-file-validate is not installed here: the key checks below still run");
        return;
    }
    for f in desktop_files() {
        let out = std::process::Command::new("desktop-file-validate").arg(&f).output().unwrap();
        let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        assert!(out.status.success() && text.trim().is_empty(), "{}: {text}", f.display());
    }
}

#[test]
fn every_entry_has_name_exec_icon_categories_and_startupwmclass() {
    let files = desktop_files();
    assert!(files.len() >= 15, "found the entries ({})", files.len());
    for f in files {
        let e = entry(&f);
        for k in ["Name", "Exec", "Icon", "Categories", "StartupWMClass"] {
            assert!(e.get(k).is_some_and(|v| !v.is_empty()), "{} has no {k}", f.display());
        }
        assert_eq!(e.get("Type").map(String::as_str), Some("Application"), "{}", f.display());
        assert!(e["Categories"].ends_with(';'), "{}: Categories ends with a semicolon", f.display());
    }
}

#[test]
fn exec_names_a_shipped_binary_and_matches_the_file_name() {
    let bins = shipped_bins();
    for f in desktop_files() {
        let e = entry(&f);
        let exec = e["Exec"].split_whitespace().next().unwrap();
        let bin = exec.rsplit('/').next().unwrap();
        assert!(bins.iter().any(|b| b == bin), "{}: Exec {exec} is not a shipped binary", f.display());
        if exec.starts_with('/') {
            assert_eq!(exec, format!("/usr/bin/{bin}"), "{}: an absolute Exec is under /usr/bin", f.display());
        }
        let stem = f.file_stem().unwrap().to_string_lossy().to_string();
        assert_eq!(stem, bin, "{}: the file is named for its binary", f.display());
        // %U %f etc. are the only field codes an entry here uses
        for tok in e["Exec"].split_whitespace().skip(1).filter(|t| t.starts_with('%')) {
            assert!(["%f", "%F", "%u", "%U"].contains(&tok), "{}: field code {tok}", f.display());
        }
    }
}

#[test]
fn icon_is_a_path_that_exists_or_a_name_the_icon_theme_has() {
    for f in desktop_files() {
        let icon = entry(&f)["Icon"].clone();
        assert!(icon_exists(&icon), "{}: no icon {icon}", f.display());
    }
}

#[test]
fn startupwmclass_is_the_app_id_the_window_sets() {
    let ids = window_app_ids();
    for f in desktop_files() {
        let e = entry(&f);
        let class = &e["StartupWMClass"];
        assert!(ids.iter().any(|(id, _)| id == class), "{}: no window sets the app_id {class}", f.display());
        let bin = e["Exec"].split_whitespace().next().unwrap().rsplit('/').next().unwrap().to_string();
        assert_eq!(class, &bin, "{}: the window class is the binary's name", f.display());
    }
}

#[test]
fn every_shipped_app_with_a_window_has_an_entry() {
    // services and helpers that open a window of their own but are started by the session, not chosen from a menu
    const NOT_MENU_APPS: [&str; 5] = ["sankasi-greeter", "sankasi-launcher", "sankasi-polkit-agent", "sankasi-hub", "sankasi-top-bar"];
    let bins = shipped_bins();
    let classes: Vec<String> = desktop_files().iter().map(|f| entry(f)["StartupWMClass"].clone()).collect();
    for (id, src) in window_app_ids() {
        if !bins.contains(&id) || NOT_MENU_APPS.contains(&id.as_str()) {
            continue;
        }
        assert!(classes.contains(&id), "{id} is shipped and opens a window ({}) but has no .desktop entry", src.display());
    }
}

#[test]
fn every_entry_is_installed_by_a_package_script() {
    let unified = std::fs::read_to_string(root().join("image/build-unified-deb.sh")).unwrap();
    let single = std::fs::read_to_string(root().join("image/build-deb.sh")).unwrap();
    for f in desktop_files() {
        let rel = f.strip_prefix(root()).unwrap().to_string_lossy().to_string();
        let name = f.file_name().unwrap().to_string_lossy().to_string();
        assert!(unified.contains(&rel) || single.contains(&name) || single.contains(&rel), "{rel} is in no package script");
    }
}
