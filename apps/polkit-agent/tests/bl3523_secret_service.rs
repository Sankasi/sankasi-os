//! BL3523: `SecretServiceKeyring` against a fake gnome-keyring Secret Service on a private bus (tests/fake_secret_service.py, dbus-python:
//! names and signatures as the real daemon's, which were checked with busctl and dbus-python against gnome-keyring 48): unlock with the old
//! password, re-key to the login password with ChangeWithMasterPassword, and the next unlock (what pam_gnome_keyring does at login) takes
//! the new password and refuses the old. gnome-keyring is not on the build hosts, so the real daemon is covered by that manual check.
use sankasi_polkit_agent::keyring::{Keyring, SecretServiceKeyring, UnlockError};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

static ENV: Mutex<()> = Mutex::new(());

struct Bus {
    dir: std::path::PathBuf,
    kids: Vec<Child>,
}

/// The build hosts' dbusmock venv, or the system's python where that has dbus-python, all the fake service needs (PC5).
fn python() -> std::path::PathBuf {
    let named = std::env::var("SANKASI_TEST_DBUSMOCK_VENV").ok();
    let venv = std::path::PathBuf::from(named.as_deref().unwrap_or("/data/sk-dbusmock-venv")).join("bin/python");
    let system = std::path::PathBuf::from("/usr/bin/python3");
    let has_dbus = || Command::new(&system).args(["-c", "import dbus.service, dbus.mainloop.glib; from gi.repository import GLib"]).stderr(Stdio::null()).status().is_ok_and(|s| s.success());
    if named.is_none() && !venv.exists() && has_dbus() {
        return system;
    }
    venv
}

impl Bus {
    fn start() -> Bus {
        let py = python();
        assert!(py.exists(), "no python3 with dbus-python and gi, and no dbusmock venv at {}", py.display());
        let dir = std::env::temp_dir().join(format!("sk3523-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("state")).unwrap();
        let sock = dir.join("bus");
        let daemon = Command::new("dbus-daemon").args(["--session", "--nofork", &format!("--address=unix:path={}", sock.display())]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().expect("dbus-daemon");
        let t0 = Instant::now();
        while !sock.exists() && t0.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(20));
        }
        let svc = Command::new(&py)
            .arg(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fake_secret_service.py"))
            .arg(format!("unix:path={}", sock.display()))
            .arg(dir.join("state"))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::inherit())
            .spawn()
            .expect("python");
        std::env::set_var("DBUS_SESSION_BUS_ADDRESS", format!("unix:path={}", sock.display()));
        Bus { dir, kids: vec![daemon, svc] }
    }
    fn state(&self, name: &str) -> String {
        std::fs::read_to_string(self.dir.join("state").join(name)).unwrap_or_default()
    }
    fn set(&self, name: &str, v: &str) {
        std::fs::write(self.dir.join("state").join(name), v).unwrap();
    }
    fn wait_for_service(&self, k: &SecretServiceKeyring) {
        let t0 = Instant::now();
        while t0.elapsed() < Duration::from_secs(10) {
            if k.is_locked().is_ok() {
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        panic!("the fake Secret Service did not come up");
    }
}

impl Drop for Bus {
    fn drop(&mut self) {
        for k in &mut self.kids {
            let _ = k.kill();
            let _ = k.wait();
        }
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

#[test]
fn a_keyring_unlocked_with_the_old_password_is_re_keyed_and_the_next_login_unlocks_with_the_new_one() {
    let _g = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let b = Bus::start();
    let data = b.dir.join("data");
    std::fs::create_dir_all(data.join("keyrings")).unwrap();
    std::env::set_var("XDG_DATA_HOME", &data);
    let k = SecretServiceKeyring::default();
    b.set("password", "oldpass");
    b.set("locked", "1");
    b.wait_for_service(&k);
    assert_eq!(k.is_locked(), Ok(true));
    // re-keying before anything was unlocked has no old password to give
    assert!(k.change_password("newpass").is_err());
    assert_eq!(b.state("password"), "oldpass");
    // a wrong password is refused and the keyring stays locked
    assert_eq!(k.unlock("wrong"), Err(UnlockError::WrongPassword));
    assert_eq!(k.is_locked(), Ok(true));
    // the old password unlocks it ...
    k.unlock("oldpass").expect("the old password unlocks");
    assert_eq!(k.is_locked(), Ok(false));
    // ... and the login password just typed becomes the keyring's
    k.change_password("newpass").expect("re-keyed");
    assert_eq!(b.state("password"), "newpass");
    assert!(b.state("log").contains("change oldpass newpass"), "{}", b.state("log"));
    // the old password is not kept after it was used: a second re-key needs an unlock first
    assert!(k.change_password("another").is_err());
    // the next login: pam_gnome_keyring unlocks with the login password, no prompt
    b.set("locked", "1");
    assert_eq!(k.unlock("oldpass"), Err(UnlockError::WrongPassword), "the old password no longer opens it");
    k.unlock("newpass").expect("the next login's unlock");
    assert_eq!(k.is_locked(), Ok(false));
}

#[test]
fn a_failed_re_key_keeps_the_old_password_for_a_retry() {
    let _g = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let b = Bus::start();
    std::env::set_var("XDG_DATA_HOME", b.dir.join("data"));
    let k = SecretServiceKeyring::default();
    b.set("password", "oldpass");
    b.set("locked", "1");
    b.wait_for_service(&k);
    k.unlock("oldpass").unwrap();
    // the keyring's password changed behind our back: the re-key is refused, and the prompt can try again
    b.set("password", "somethingelse");
    assert!(k.change_password("newpass").is_err());
    b.set("password", "oldpass");
    k.change_password("newpass").expect("the retry");
    assert_eq!(b.state("password"), "newpass");
}

#[test]
fn create_new_sets_the_old_keyring_aside_starts_a_fresh_daemon_and_makes_the_new_one_the_default() {
    let _g = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let b = Bus::start();
    let data = b.dir.join("data");
    std::fs::create_dir_all(data.join("keyrings")).unwrap();
    std::fs::write(data.join("keyrings/login.keyring"), "old keyring").unwrap();
    std::env::set_var("XDG_DATA_HOME", &data);
    // a stub for gnome-keyring-daemon (the test must never touch a real daemon of the machine it runs on) that records how it was called
    let bin = b.dir.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let stub = bin.join("gnome-keyring-daemon");
    std::fs::write(&stub, format!("#!/bin/sh\necho \"$@\" >> {}/daemon-args\n", b.dir.display())).unwrap();
    Command::new("chmod").arg("755").arg(&stub).status().unwrap();
    std::env::set_var("PATH", format!("{}:{}", bin.display(), std::env::var("PATH").unwrap_or_default()));
    let k = SecretServiceKeyring::default();
    b.set("password", "oldpass");
    b.set("locked", "1");
    b.wait_for_service(&k);
    k.create_new("brandnew").expect("a new keyring");
    // the old file is kept aside, never deleted
    let aside: Vec<_> = std::fs::read_dir(data.join("keyrings")).unwrap().filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    assert!(!aside.contains(&"login.keyring".to_string()), "{aside:?}");
    let kept = aside.iter().find(|n| n.starts_with("login.keyring.old-")).expect("kept aside");
    assert_eq!(std::fs::read_to_string(data.join("keyrings").join(kept)).unwrap(), "old keyring");
    // the fresh daemon: replace, no --login (gnome-keyring refuses --replace with --login)
    assert_eq!(std::fs::read_to_string(b.dir.join("daemon-args")).unwrap().trim(), "--replace --daemonize --components=secrets");
    // the new collection has the new password, is labelled login and is the default
    assert_eq!(b.state("password"), "brandnew");
    assert!(b.state("log").contains("create login brandnew"), "{}", b.state("log"));
    assert!(b.state("log").contains("setalias default /org/freedesktop/secrets/collection/login"));
    assert_eq!(k.is_locked(), Ok(false));
}
