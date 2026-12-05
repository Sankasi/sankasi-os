//! BL2289 (tools/pam, P1): the test-only PAM services for the lock and unlock tests, `sankasi-test` and `sankasi-test-faillock`
//! (tools/pam), selected by `SANKASI_PAM_SERVICE` and never installed. The harness installs them into a private directory with a
//! throwaway user database and authenticates through the real libpam: the right and the wrong password, three failures tripping the
//! faillock variant, and the files being absent from the packaging.
use sankasi_compositor::session::pam_auth::{self, AuthEvent, PamAuthHandle};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

// pam_faillock keeps no tally for a name the system does not know, so the two users are accounts every host has; the database, the
// passwords and the tally directory are the test's own, and the system never sees these logins
const USER: &str = "nobody";
const OTHER: &str = "daemon";
const RIGHT: &str = "right-pw-2289";

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_path_buf()
}

/// The services installed the way a test installs them; resets PAM to the system's when it goes.
struct Stack(tempfile::TempDir);
impl Stack {
    fn new() -> Self {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path().to_str().unwrap().to_string();
        for name in ["sankasi-test", "sankasi-test-faillock"] {
            let text = std::fs::read_to_string(repo().join("tools/pam").join(name)).unwrap().replace("@DIR@", &d);
            std::fs::write(dir.path().join(name), text).unwrap();
        }
        std::fs::copy(repo().join("tools/pam/check-password.sh"), dir.path().join("check-password.sh")).unwrap();
        std::fs::set_permissions(dir.path().join("check-password.sh"), std::fs::Permissions::from_mode(0o755)).unwrap();
        std::fs::write(dir.path().join("users.db"), format!("{USER}:{RIGHT}\n{OTHER}:other-pw\n")).unwrap();
        std::fs::create_dir(dir.path().join("faillock")).unwrap();
        pam_auth::use_test_confdir(Some(dir.path().to_path_buf()));
        Stack(dir)
    }
    fn service(&self, name: &str) {
        std::env::set_var("SANKASI_PAM_SERVICE", name);
    }
}
impl Drop for Stack {
    fn drop(&mut self) {
        pam_auth::use_test_confdir(None);
        std::env::remove_var("SANKASI_PAM_SERVICE");
    }
}

/// One authentication attempt through the real PAM thread: its final event.
fn attempt(user: &str, password: &str) -> AuthEvent {
    let h = PamAuthHandle::start(user);
    h.submit(password.to_string());
    let t = Instant::now();
    loop {
        for e in h.events() {
            if matches!(e, AuthEvent::Success | AuthEvent::Failure(_)) {
                return e;
            }
        }
        assert!(t.elapsed() < Duration::from_secs(10), "PAM answered");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn ok(e: &AuthEvent) -> bool {
    matches!(e, AuthEvent::Success)
}

#[test]
fn bl2289_the_test_services_authenticate_a_throwaway_user_and_the_faillock_variant_locks_after_three_failures() {
    let stack = Stack::new();

    // sankasi-test: the right password, a wrong one, the wrong user, an empty one
    stack.service("sankasi-test");
    assert!(ok(&attempt(USER, RIGHT)), "the right password");
    assert!(matches!(attempt(USER, "wrong"), AuthEvent::Failure(ref m) if m == "Incorrect password"), "a wrong password is `Incorrect password`");
    assert!(!ok(&attempt("bl2289-stranger", RIGHT)), "a user the database does not have");
    assert!(!ok(&attempt(USER, "")), "an empty password");
    assert!(ok(&attempt(OTHER, "other-pw")), "another user of the database");
    // no lockout without faillock: five failures and the right password still works
    for _ in 0..5 {
        assert!(!ok(&attempt(USER, "wrong")));
    }
    assert!(ok(&attempt(USER, RIGHT)), "sankasi-test never locks");

    // sankasi-test-faillock: three failures lock the user; the right password is then refused
    stack.service("sankasi-test-faillock");
    assert!(ok(&attempt(USER, RIGHT)), "the right password before any failure");
    for n in 1..=3 {
        assert!(!ok(&attempt(USER, "wrong")), "failure {n}");
    }
    assert!(!ok(&attempt(USER, RIGHT)), "locked: even the right password is refused after three failures");
    assert!(
        std::fs::read_dir(stack.0.path().join("faillock")).unwrap().any(|e| e.unwrap().file_name() == USER),
        "the tally is in the private directory"
    );
    // a different user is not locked, and two failures do not lock
    assert!(ok(&attempt(OTHER, "other-pw")), "another user is not locked");
    for _ in 0..2 {
        assert!(!ok(&attempt(OTHER, "wrong")));
    }
    assert!(ok(&attempt(OTHER, "other-pw")), "two failures do not lock, and a success resets the count");
}

/// The services are test files: nothing that builds the image or the packages reads tools/pam, and the production PAM files are the
/// only ones it installs (image/pam).
#[test]
fn bl2289_the_test_services_are_not_part_of_the_image_or_the_packages() {
    let root = repo();
    for f in ["sankasi-test", "sankasi-test-faillock", "check-password.sh"] {
        assert!(root.join("tools/pam").join(f).is_file(), "{f} exists in tools/pam");
    }
    let mut scripts: Vec<PathBuf> = vec![root.join("image/build-deb.sh")];
    for dir in ["image", "tools/ci"] {
        if let Ok(rd) = std::fs::read_dir(root.join(dir)) {
            scripts.extend(rd.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "sh")));
        }
    }
    for s in &scripts {
        let text = std::fs::read_to_string(s).unwrap_or_default();
        for needle in ["tools/pam", "sankasi-test", "check-password.sh"] {
            assert!(!text.contains(needle), "{} must not reference {needle}", s.display());
        }
    }
    // what the package installs under /etc/pam.d comes from image/ only
    let deb = std::fs::read_to_string(root.join("image/build-deb.sh")).unwrap();
    let pam_lines: Vec<&str> = deb.lines().filter(|l| l.contains("/etc/pam.d/")).collect();
    assert!(!pam_lines.is_empty());
    assert!(pam_lines.iter().all(|l| !l.contains("test")), "{pam_lines:?}");
    assert!(!root.join("image/pam").join("sankasi-test").exists());
}
