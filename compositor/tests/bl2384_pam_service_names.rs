//! BL2384 (compositor/pam, P1): every PAM service the code authenticates through has a file in the package's /etc/pam.d. The lock screen
//! used to ask for `sankasi-shell` while the package installs `sankasi-shell`, so unlocking worked only through /etc/pam.d/other's fallback
//! to common-auth and the service's own rules never applied. This reads the packaging (image/build-deb.sh, image/pam, image/greetd) and
//! the sources, so the two cannot drift apart again.
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_path_buf()
}

/// The names the package puts in /etc/pam.d: every `/etc/pam.d/<name>` build-deb.sh installs or lists.
fn packaged_pam_services() -> BTreeSet<String> {
    let deb = std::fs::read_to_string(repo().join("image/build-deb.sh")).unwrap();
    let mut out = BTreeSet::new();
    for line in deb.lines() {
        let mut rest = line;
        while let Some(i) = rest.find("/etc/pam.d/") {
            let after = &rest[i + "/etc/pam.d/".len()..];
            let name: String = after.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_' || *c == '.').collect();
            if !name.is_empty() {
                out.insert(name);
            }
            rest = after;
        }
    }
    out
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        let name = p.file_name().unwrap().to_string_lossy().into_owned();
        if p.is_dir() {
            if !matches!(name.as_str(), "target" | "third_party" | ".git") {
                rust_files(&p, out);
            }
        } else if name.ends_with(".rs") {
            out.push(p);
        }
    }
}

#[test]
fn bl2384_the_production_pam_service_is_a_file_the_package_installs() {
    let services = packaged_pam_services();
    let name = sankasi_compositor::session::pam_auth::PRODUCTION_SERVICE;
    assert_eq!(name, "sankasi-shell");
    assert!(services.contains(name), "the lock screen's service {name} is not installed by the package (it installs {services:?})");
    // and the file it installs is the one in the repository
    assert!(repo().join("image/pam").join(name).is_file(), "image/pam/{name} exists");
    assert!(!services.iter().any(|s| s.starts_with("ciyora-")), "no stale ciyora-* PAM service is installed: {services:?}");
}

#[test]
fn bl2384_every_greetd_service_has_a_packaged_file() {
    let services = packaged_pam_services();
    let mut checked = 0;
    let mut texts = vec![std::fs::read_to_string(repo().join("image/build-deb.sh")).unwrap()];
    if let Ok(rd) = std::fs::read_dir(repo().join("image/greetd")) {
        texts.extend(rd.flatten().filter_map(|e| std::fs::read_to_string(e.path()).ok()));
    }
    for text in texts {
        for line in text.lines().map(str::trim).filter(|l| l.starts_with("service") && l.contains('=')) {
            let name = line.split('=').nth(1).unwrap().trim().trim_matches('"').to_string();
            assert!(services.contains(&name), "greetd asks for the PAM service {name}, which the package does not install ({services:?})");
            checked += 1;
        }
    }
    assert!(checked >= 2, "found the greetd service lines: {checked}");
}

/// A new caller of pam_start must be added here knowingly, with its service checked above: no other source starts PAM.
#[test]
fn bl2384_the_only_pam_caller_is_the_compositors_pam_auth() {
    let mut files = Vec::new();
    for d in ["compositor", "apps", "crates", "shell"] {
        rust_files(&repo().join(d), &mut files);
    }
    let callers: BTreeSet<String> = files
        .iter()
        .filter(|p| !p.to_string_lossy().contains("/tests/") && !p.to_string_lossy().ends_with("_tests.rs"))
        .filter(|p| std::fs::read_to_string(p).is_ok_and(|t| t.contains("pam_start(") || t.contains("pam_start_confdir(")))
        .map(|p| p.strip_prefix(repo()).unwrap().to_string_lossy().into_owned())
        .collect();
    assert_eq!(callers, BTreeSet::from(["compositor/src/session/pam_auth.rs".to_string()]), "PAM callers: {callers:?}");
    // and no source names a sankasi-* PAM service file
    for f in &files {
        let t = std::fs::read_to_string(f).unwrap_or_default();
        for bad in ["/etc/pam.d/sankasi-", "pam.d/sankasi-"] {
            assert!(!t.contains(bad) || f.to_string_lossy().ends_with("bl2384_pam_service_names.rs"), "{} names {bad}", f.display());
        }
    }
}
