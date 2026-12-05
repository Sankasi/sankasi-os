//! BL2002, BL2003, BL2004, BL2042, BL2043: the share and policy services.
use sankasi_files_services::*;
use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::os::unix::fs::PermissionsExt;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

struct Manual(AtomicU64);
impl Clock for Manual {
    fn now(&self) -> u64 {
        self.0.load(Ordering::SeqCst)
    }
}
fn clock(t: u64) -> Arc<Manual> {
    Arc::new(Manual(AtomicU64::new(t)))
}

fn shares(dir: &std::path::Path, c: Arc<Manual>) -> ShareService {
    ShareService::new(dir.join("shares.json"), c)
}

fn doc(path: &std::path::Path) -> serde_json::Value {
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

// ---- BL2002 ---------------------------------------------------------------------------------------------------------------

#[test]
fn create_and_revoke_write_the_json_atomically_with_mode_0600() {
    let d = tempfile::tempdir().unwrap();
    let s = shares(d.path(), clock(1_000));
    let f = d.path().join("shares.json");
    let id = s.create(1000, "/home/me/report.pdf", "view", 3600).unwrap();
    let j = doc(&f);
    assert_eq!(j["links"].as_array().unwrap().len(), 1);
    let l = &j["links"][0];
    assert_eq!((l["id"].as_str(), l["name"].as_str(), l["scope"].as_str(), l["expires"].as_u64(), l["revoked"].as_bool()), (Some(id.as_str()), Some("report.pdf"), Some("view"), Some(4_600), Some(false)));
    assert_eq!(std::fs::metadata(&f).unwrap().permissions().mode() & 0o777, 0o600);
    s.revoke(1000, &id).unwrap();
    assert_eq!(doc(&f)["links"][0]["revoked"], true);
    assert!(!d.path().join("shares.json.tmp").exists(), "no temp file is left after a clean write");
    assert_eq!(std::fs::metadata(&f).unwrap().permissions().mode() & 0o777, 0o600);
}

#[test]
fn a_crash_before_the_rename_leaves_the_old_file_intact() {
    let d = tempfile::tempdir().unwrap();
    let s = shares(d.path(), clock(1_000));
    let f = d.path().join("shares.json");
    let id = s.create(1000, "/home/me/a.txt", "view", 0).unwrap();
    let before = std::fs::read(&f).unwrap();
    s.store.crash_before_rename.store(true, Ordering::SeqCst);
    assert!(s.create(1000, "/home/me/b.txt", "edit", 0).is_err());
    assert!(s.revoke(1000, &id).is_err());
    assert_eq!(std::fs::read(&f).unwrap(), before, "byte for byte the old file");
    s.store.crash_before_rename.store(false, Ordering::SeqCst);
    // and the service carries on from it
    s.create(1000, "/home/me/b.txt", "edit", 0).unwrap();
    assert_eq!(doc(&f)["links"].as_array().unwrap().len(), 2);
}

#[test]
fn two_concurrent_creates_both_persist() {
    let d = tempfile::tempdir().unwrap();
    let s = Arc::new(shares(d.path(), clock(1_000)));
    let handles: Vec<_> = (0..16).map(|i| {
        let s = s.clone();
        std::thread::spawn(move || s.create(1000, &format!("/home/me/file{i}.txt"), "view", 0).unwrap())
    }).collect();
    let ids: Vec<String> = handles.into_iter().map(|h| h.join().unwrap()).collect();
    let links = doc(&d.path().join("shares.json"))["links"].as_array().unwrap().clone();
    assert_eq!(links.len(), 16, "no create was lost");
    for id in ids {
        assert!(links.iter().any(|l| l["id"].as_str() == Some(&id)));
    }
}

// ---- BL2003 ---------------------------------------------------------------------------------------------------------------

#[test]
fn a_link_is_active_at_59_minutes_expired_at_61_and_stays_listed() {
    let d = tempfile::tempdir().unwrap();
    let c = clock(10_000);
    let s = shares(d.path(), c.clone());
    let id = s.create(1000, "/home/me/a.txt", "view", 3600).unwrap();
    c.0.store(10_000 + 59 * 60, Ordering::SeqCst);
    assert_eq!(s.list(1000).unwrap()[0]["expired"], false);
    c.0.store(10_000 + 61 * 60, Ordering::SeqCst);
    let l = s.list(1000).unwrap();
    assert_eq!(l.len(), 1, "never silently deleted");
    assert_eq!((l[0]["id"].as_str(), l[0]["expired"].as_bool()), (Some(id.as_str()), Some(true)));
    // the timer's sweep does the same without a List
    let d2 = tempfile::tempdir().unwrap();
    let c2 = clock(0);
    let s2 = shares(d2.path(), c2.clone());
    s2.create(1000, "/home/me/a.txt", "view", 10).unwrap();
    c2.0.store(11, Ordering::SeqCst);
    assert_eq!(s2.sweep().unwrap(), 1);
    assert_eq!(doc(&d2.path().join("shares.json"))["links"][0]["expired"], true);
    assert_eq!(s2.sweep().unwrap(), 0, "once");
    // a revoked link is not turned into an expired one
    let id3 = s2.create(1000, "/home/me/b.txt", "view", 5).unwrap();
    s2.revoke(1000, &id3).unwrap();
    c2.0.store(100, Ordering::SeqCst);
    s2.sweep().unwrap();
    let j = doc(&d2.path().join("shares.json"));
    assert_eq!((j["links"][1]["revoked"].as_bool(), j["links"][1]["expired"].as_bool()), (Some(true), Some(false)));
}

// ---- BL2043 ---------------------------------------------------------------------------------------------------------------

#[test]
fn ids_are_distinct_128_bit_values_and_each_user_sees_and_revokes_only_their_own() {
    let d = tempfile::tempdir().unwrap();
    let s = shares(d.path(), clock(1));
    let mut seen = std::collections::HashSet::new();
    for i in 0..1000 {
        let uid = if i % 2 == 0 { 1000 } else { 1001 };
        let id = s.create(uid, &format!("/home/u{uid}/f{i}.txt"), "view", 0).unwrap();
        assert_eq!(id.len(), 32, "128 bits as hex");
        assert!(id.chars().all(|c| c.is_ascii_hexdigit()));
        assert!(seen.insert(id), "an id repeated");
    }
    assert_eq!(s.list(1000).unwrap().len(), 500);
    assert_eq!(s.list(1001).unwrap().len(), 500);
    assert!(s.list(1000).unwrap().iter().all(|l| l["owner"] == 1000));
    assert!(s.list(4242).unwrap().is_empty());
    // cross-user revoke: a named error and the link is unchanged
    let theirs = s.list(1001).unwrap()[0]["id"].as_str().unwrap().to_string();
    let before = std::fs::read(d.path().join("shares.json")).unwrap();
    assert_eq!(s.revoke(1000, &theirs), Err(ShareError::NotOwner));
    assert_eq!(std::fs::read(d.path().join("shares.json")).unwrap(), before);
    assert_eq!(s.revoke(1000, "00000000000000000000000000000000"), Err(ShareError::NotFound));
    s.revoke(1001, &theirs).unwrap();
}

// ---- the bus -------------------------------------------------------------------------------------------------------------

struct Bus {
    daemon: Child,
    address: String,
}
impl Drop for Bus {
    fn drop(&mut self) {
        let _ = self.daemon.kill();
        let _ = self.daemon.wait();
    }
}
fn bus() -> Bus {
    let mut daemon = Command::new("dbus-daemon").args(["--session", "--nofork", "--print-address=1"]).stdout(Stdio::piped()).spawn().expect("dbus-daemon");
    let mut address = String::new();
    BufReader::new(daemon.stdout.take().unwrap()).read_line(&mut address).unwrap();
    Bus { daemon, address: address.trim().to_string() }
}

struct Users(Mutex<HashMap<String, u32>>);
impl Identity for Users {
    fn uid_of(&self, sender: &str) -> Result<u32, String> {
        self.0.lock().unwrap().get(sender).copied().ok_or_else(|| "unknown caller".to_string())
    }
}

#[test]
fn the_share_service_over_the_bus_serves_each_caller_its_own_links() {
    let d = tempfile::tempdir().unwrap();
    let b = bus();
    let users = Arc::new(Users(Mutex::new(HashMap::new())));
    let svc = Arc::new(shares(d.path(), clock(1_000)));
    let _conn = zbus::blocking::connection::Builder::address(b.address.as_str()).unwrap().serve_at(SHARE_OBJECT_PATH, ShareBus { service: svc, identity: users.clone() }).unwrap().name(SHARE_BUS_NAME).unwrap().build().unwrap();
    let alice = Client::share(Some(&b.address)).unwrap();
    let bob = Client::share(Some(&b.address)).unwrap();
    // each connection has its own unique name: find them as the service sees them
    let name_of = |c: &Client| {
        let _ = c;
    };
    name_of(&alice);
    // map unique names to users by asking the bus daemon who is connected through each client
    let a_name = alice_name(&b.address, &alice);
    let b_name = alice_name(&b.address, &bob);
    users.0.lock().unwrap().insert(a_name, 1000);
    users.0.lock().unwrap().insert(b_name, 1001);
    let a_id = alice.create("/home/alice/a.txt", "view", 600).unwrap();
    let b_id = bob.create("/home/bob/b.txt", "edit", 0).unwrap();
    assert_eq!(alice.list().unwrap().len(), 1);
    assert_eq!(bob.list().unwrap()[0]["id"].as_str(), Some(b_id.as_str()));
    let err = bob.revoke(&a_id).unwrap_err();
    assert!(matches!(&err, ClientError::Service { name, .. } if name == "NotOwner"), "{err:?}");
    assert_eq!(alice.list().unwrap()[0]["revoked"], false);
    alice.revoke(&a_id).unwrap();
    assert_eq!(alice.list().unwrap()[0]["revoked"], true);
}

/// The unique bus name of a client's connection, as the daemon knows it.
fn alice_name(_address: &str, c: &Client) -> String {
    c.unique_name()
}

// ---- BL2004 / BL2042 --------------------------------------------------------------------------------------------------------

struct Polkit(Mutex<Decision>);
impl Authority for Polkit {
    fn check(&self, _: &str, action: &str) -> Decision {
        assert_eq!(action, POLICY_ACTION);
        *self.0.lock().unwrap()
    }
}

fn policy(dir: &std::path::Path, d: Decision) -> PolicyService {
    PolicyService::new(dir.join("managed.json"), Arc::new(Polkit(Mutex::new(d))))
}

#[test]
fn an_administrator_sets_a_policy_and_requests_a_wipe_a_standard_user_is_refused_and_ack_clears_it() {
    let d = tempfile::tempdir().unwrap();
    let f = d.path().join("managed.json");
    let admin = policy(d.path(), Decision::Allowed);
    admin.set_policy(":1.1", "Corporate offline", &["/cache/a.pdf".into(), "/cache/b.pdf".into()]).unwrap();
    admin.request_wipe(":1.1").unwrap();
    let j = doc(&f);
    assert_eq!((j["version"].as_u64(), j["wipe_requested"].as_bool()), (Some(1), Some(true)));
    assert_eq!(j["policies"][0]["name"], "Corporate offline");
    assert_eq!(j["policies"][0]["files"].as_array().unwrap().len(), 2);
    assert_eq!(std::fs::metadata(&f).unwrap().permissions().mode() & 0o777, 0o600);
    // a standard user: refused, and the file does not change
    let before = std::fs::read(&f).unwrap();
    let user = policy(d.path(), Decision::Denied);
    assert_eq!(user.set_policy(":1.2", "Evil", &["/etc/passwd".into()]), Err(PolicyError::NotAuthorized));
    assert_eq!(user.request_wipe(":1.2"), Err(PolicyError::NotAuthorized));
    assert_eq!(policy(d.path(), Decision::Cancelled).request_wipe(":1.3"), Err(PolicyError::Cancelled));
    assert_eq!(std::fs::read(&f).unwrap(), before);
    // Files acknowledges the wipe
    user.ack_wipe().unwrap();
    assert_eq!(doc(&f)["wipe_requested"], false);
    assert_eq!(doc(&f)["policies"][0]["name"], "Corporate offline", "the policy stays");
}

#[test]
fn a_newer_version_is_refused_untouched_and_a_version_less_file_is_migrated_once() {
    let d = tempfile::tempdir().unwrap();
    let f = d.path().join("managed.json");
    let admin = policy(d.path(), Decision::Allowed);
    // version 99: refused, byte for byte unchanged
    std::fs::write(&f, r#"{"version":99,"policies":[],"wipe_requested":false}"#).unwrap();
    let before = std::fs::read(&f).unwrap();
    assert_eq!(admin.set_policy(":1.1", "x", &[]), Err(PolicyError::UnsupportedVersion(99)));
    assert_eq!(admin.request_wipe(":1.1"), Err(PolicyError::UnsupportedVersion(99)));
    assert_eq!(admin.ack_wipe(), Err(PolicyError::UnsupportedVersion(99)));
    assert_eq!(admin.migrate(), Err(PolicyError::UnsupportedVersion(99)));
    assert_eq!(std::fs::read(&f).unwrap(), before);
    // a file from before versions: migrated once, nothing else changes
    std::fs::write(&f, r#"{"policies":[{"name":"Old","files":["/c/x"]}],"wipe_requested":false}"#).unwrap();
    assert_eq!(admin.migrate(), Ok(true));
    let j = doc(&f);
    assert_eq!((j["version"].as_u64(), j["policies"][0]["name"].as_str()), (Some(1), Some("Old")));
    let migrated = std::fs::read(&f).unwrap();
    assert_eq!(admin.migrate(), Ok(false), "only once");
    assert_eq!(std::fs::read(&f).unwrap(), migrated);
    // writing version 1 from nothing
    let d2 = tempfile::tempdir().unwrap();
    policy(d2.path(), Decision::Allowed).request_wipe(":1.1").unwrap();
    assert_eq!(doc(&d2.path().join("managed.json"))["version"], 1);
}

#[test]
fn the_policy_service_over_the_bus_names_its_refusals() {
    let d = tempfile::tempdir().unwrap();
    let b = bus();
    let svc = Arc::new(policy(d.path(), Decision::Denied));
    let _conn = zbus::blocking::connection::Builder::address(b.address.as_str()).unwrap().serve_at(POLICY_OBJECT_PATH, PolicyBus(svc)).unwrap().name(POLICY_BUS_NAME).unwrap().build().unwrap();
    let c = Client::policy(Some(&b.address)).unwrap();
    let e = c.set_policy("P", &["/x".into()]).unwrap_err();
    assert!(matches!(&e, ClientError::Service { name, .. } if name == "NotAuthorized"), "{e:?}");
    assert!(!d.path().join("managed.json").exists(), "refused: nothing written");
    c.ack_wipe().unwrap();
    assert_eq!(doc(&d.path().join("managed.json"))["wipe_requested"], false);
}
