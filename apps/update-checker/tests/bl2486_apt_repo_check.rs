//! BL2486: the update checker against a real (local) apt repository: `apt-get update` reads its `Packages.gz`, and the list the checker
//! reads (`sankasi_updates::read_upgradable`, the same one the Store's Updates tab and the bar badge use) holds the available updates
//! grouped security / not security, with their download sizes; a manual check completes within 10 s; a package that appears in the
//! repository later is picked up by the next update; and a metered connection skips the automatic check unless the person allowed it.
//! No network: two flat `file:` repositories built here (a security archive and an updates archive) and a private apt configuration.
use sankasi_updates::{check_allowed, read_upgradable, Schedule, Summary, UpdateGroup};
use std::{fs, path::Path, process::Command, time::Instant};

/// A flat repository at `dir`: `Packages` + `Packages.gz` of `(name, version, size)` stanzas and a `Release` naming the suite.
fn repository(dir: &Path, suite: &str, packages: &[(&str, &str, u64)]) {
    fs::create_dir_all(dir).unwrap();
    let mut text = String::new();
    for (name, version, size) in packages {
        text.push_str(&format!(
            "Package: {name}\nVersion: {version}\nArchitecture: amd64\nMaintainer: Test <test@example.invalid>\nInstalled-Size: {}\nFilename: ./{name}_{version}_amd64.deb\nSize: {size}\nDescription: {name}\n\n",
            size / 1024 * 3
        ));
    }
    fs::write(dir.join("Packages"), &text).unwrap();
    let status = Command::new("gzip").args(["-kf", "Packages"]).current_dir(dir).status().unwrap();
    assert!(status.success());
    let release = Command::new("apt-ftparchive")
        .args(["-o", &format!("APT::FTPArchive::Release::Suite={suite}"), "-o", &format!("APT::FTPArchive::Release::Codename={suite}"), "-o", "APT::FTPArchive::Release::Architectures=amd64", "release", "."])
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(release.status.success(), "{}", String::from_utf8_lossy(&release.stderr));
    fs::write(dir.join("Release"), release.stdout).unwrap();
}

/// What is installed: each package at an older version.
fn installed(path: &Path, packages: &[(&str, &str)]) {
    let mut text = String::new();
    for (name, version) in packages {
        text.push_str(&format!("Package: {name}\nStatus: install ok installed\nPriority: optional\nSection: misc\nInstalled-Size: 10\nMaintainer: Test <test@example.invalid>\nArchitecture: amd64\nVersion: {version}\nDescription: {name}\n\n"));
    }
    fs::write(path, text).unwrap();
}

/// A private apt configuration: its own state, cache and sources, no locking, no root, no network.
fn apt_config(root: &Path, security: &Path, updates: &Path) -> std::path::PathBuf {
    let r = root.display();
    fs::write(root.join("sources.list"), format!("deb [trusted=yes] file:{} ./\ndeb [trusted=yes] file:{} ./\n", security.display(), updates.display())).unwrap();
    for d in ["state/lists/partial", "cache/archives/partial", "sources.list.d", "apt.conf.d", "preferences.d", "log"] {
        fs::create_dir_all(root.join(d)).unwrap();
    }
    let config = format!(
        "Dir \"/\";\nDir::State \"{r}/state\";\nDir::State::lists \"{r}/state/lists\";\nDir::State::status \"{r}/status\";\nDir::Cache \"{r}/cache\";\nDir::Etc \"{r}\";\nDir::Etc::sourcelist \"{r}/sources.list\";\nDir::Etc::sourceparts \"{r}/sources.list.d\";\nDir::Etc::parts \"{r}/apt.conf.d\";\nDir::Etc::main \"{r}/apt.conf\";\nDir::Etc::preferences \"{r}/preferences\";\nDir::Etc::preferencesparts \"{r}/preferences.d\";\nDir::Log \"{r}/log\";\nDebug::NoLocking \"true\";\nAPT::Architecture \"amd64\";\nAPT::Architectures \"amd64\";\nAcquire::Languages \"none\";\nAPT::Sandbox::User \"\";\nAPT::Get::AllowUnauthenticated \"true\";\n"
    );
    let path = root.join("apt.conf");
    fs::write(&path, config).unwrap();
    path
}

fn update(config: &Path) {
    let out = Command::new("apt-get").arg("update").env("APT_CONFIG", config).env("LC_ALL", "C").output().unwrap();
    assert!(out.status.success(), "apt-get update: {}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
}

#[test]
fn bl2486_a_check_against_a_local_repository_groups_three_security_and_two_other_updates_within_ten_seconds() {
    let root = tempfile::tempdir().unwrap();
    let (security, updates) = (root.path().join("security"), root.path().join("updates"));
    repository(&security, "trixie-security", &[("libssl3", "3.5.1-1", 2_000_000), ("openssh-client", "10.0-2", 900_000), ("sudo", "1.9.17-2", 1_100_000)]);
    repository(&updates, "stable-updates", &[("firefox-esr", "140.4.0-1", 60_000_000), ("tzdata", "2026b-1", 400_000)]);
    installed(
        &root.path().join("status"),
        &[("libssl3", "3.5.0-1"), ("openssh-client", "10.0-1"), ("sudo", "1.9.17-1"), ("firefox-esr", "140.3.0-1"), ("tzdata", "2026a-1")],
    );
    let config = apt_config(root.path(), &security, &updates);
    // the checker's apt calls (`apt list --upgradable`, `apt-cache show`) read this configuration; no other test of this binary runs
    std::env::set_var("APT_CONFIG", &config);
    std::env::set_var("LC_ALL", "C");

    // the manual check: refresh the indexes from the repository and read the list, within 10 s
    let started = Instant::now();
    update(&config);
    let items = read_upgradable().expect("apt can be run");
    assert!(started.elapsed().as_secs() < 10, "a manual check takes under 10 s, took {:?}", started.elapsed());

    assert_eq!(items.len(), 5, "{items:?}");
    let group = |g: UpdateGroup| -> Vec<&str> {
        let mut names: Vec<&str> = items.iter().filter(|i| i.group == g).map(|i| i.package.as_str()).collect();
        names.sort_unstable();
        names
    };
    assert_eq!(group(UpdateGroup::Security), ["libssl3", "openssh-client", "sudo"], "the security archive's three");
    assert_eq!(group(UpdateGroup::Apps), ["firefox-esr", "tzdata"], "the other two");
    assert!(group(UpdateGroup::SankasiOs).is_empty());
    let ssl = items.iter().find(|i| i.package == "libssl3").unwrap();
    assert_eq!((ssl.old_version.as_str(), ssl.new_version.as_str(), ssl.download_bytes), ("3.5.0-1", "3.5.1-1", 2_000_000), "versions and download size come from Packages.gz");
    let summary = Summary::of(&items, false);
    assert_eq!((summary.total, summary.security, summary.apps), (5, 3, 2));
    assert_eq!(summary.download_bytes, 2_000_000 + 900_000 + 1_100_000 + 60_000_000 + 400_000);

    // the repository moves on: a sixth update appears in the index; the next check sees it
    repository(&updates, "stable-updates", &[("firefox-esr", "140.4.0-1", 60_000_000), ("tzdata", "2026b-1", 400_000), ("curl", "8.14.1-2", 300_000)]);
    let mut status = fs::read_to_string(root.path().join("status")).unwrap();
    status.push_str("Package: curl\nStatus: install ok installed\nPriority: optional\nSection: misc\nInstalled-Size: 10\nMaintainer: Test <test@example.invalid>\nArchitecture: amd64\nVersion: 8.14.1-1\nDescription: curl\n\n");
    fs::write(root.path().join("status"), status).unwrap();
    update(&config);
    let later = read_upgradable().unwrap();
    assert_eq!(later.len(), 6);
    assert!(later.iter().any(|i| i.package == "curl" && i.group == UpdateGroup::Apps));
}

#[test]
fn bl2486_an_automatic_check_on_a_metered_connection_is_skipped_unless_the_person_allowed_it() {
    // (the binary-level run with an injected metered link is bl2328_no_run_on_metered_unless_forced_or_allowed)
    let (daily, now) = (Schedule::Daily, 1_000_000u64);
    assert!(check_allowed(daily, None, now, false, false, false), "unmetered: due, so it runs");
    assert!(!check_allowed(daily, None, now, true, false, false), "metered, not allowed: skipped");
    assert!(check_allowed(daily, None, now, true, true, false), "metered and allowed: runs");
    assert!(check_allowed(daily, None, now, true, false, true), "a manual check (force) always runs");
}
