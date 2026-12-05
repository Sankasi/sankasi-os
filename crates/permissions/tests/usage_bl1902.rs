//! BL1902 (settings-host.md 9.1): the broker's `review` reply carries a `usage` list, so the Settings capability list can show what a
//! component was granted apart from what it used: two grants, one used, only the used one has a usage row with a date.
#![cfg(feature = "service")]
mod signed_fixture;
use sankasi_permissions::consent::*;
use sankasi_permissions::service::{spawn, Config};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;

struct Conn(BufReader<UnixStream>);
impl Conn {
    fn open(p: &Path) -> Conn {
        Conn(BufReader::new(UnixStream::connect(p).unwrap()))
    }
    fn call(&mut self, v: Value) -> Value {
        writeln!(self.0.get_mut(), "{v}").unwrap();
        let mut l = String::new();
        self.0.read_line(&mut l).unwrap();
        serde_json::from_str(&l).unwrap_or(Value::Null)
    }
}

fn my_group() -> u32 {
    // SAFETY: getegid has no failure mode and touches no memory
    unsafe { libc::getegid() }
}

#[test]
fn bl1902_review_reports_when_each_grant_was_last_used_and_an_unused_grant_has_no_row() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    std::env::set_var("SANKASI_TRUST_DIR", p.join("trust-does-not-exist"));
    std::env::set_var("SANKASI_TRUSTED_SIGNING_KEY", signed_fixture::testing::platform_key_hex());
    signed_fixture::testing::install(
        &p.join("packages"),
        &json!({"id": "notes", "name": "Notes", "permissions": ["files.read", "contacts.read"]}),
        &[],
    );
    let c = Config {
        socket: p.join("run/permissions.sock"),
        surface_socket: p.join("run/surface.sock"),
        state_dir: p.join("state"),
        packages_dir: p.join("packages"),
        apps_dir: p.join("apps"),
        surface_gid: my_group(),
    };
    let (host, surface) = (c.socket.clone(), c.surface_socket.clone());
    spawn(c).unwrap();
    let app = |m: &str, what: &str| json!({"method": m, "signer": PLATFORM_SIGNER, "app_id": "notes", "what": what, "session": "s1"});

    // the person grants both capabilities at the trusted surface
    let mut surf = Conn::open(&surface);
    for what in ["files.read", "contacts.read"] {
        let h = host.clone();
        let req = app("ask", what);
        let asker = std::thread::spawn(move || Conn::open(&h).call(req));
        let prompt = surf.call(json!({"method": "next", "wait_ms": 10000}))["prompt"].clone();
        assert_eq!(surf.call(json!({"method": "answer", "id": prompt["id"], "nonce": prompt["nonce"], "allow": true}))["ok"], true);
        assert_eq!(asker.join().unwrap()["state"], "allowed");
    }

    let mut c = Conn::open(&host);
    // both are granted, neither used yet (the asking is not a use)
    let r = c.call(json!({"method": "review"}));
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(r["grants"].as_array().unwrap().len(), 2);
    assert_eq!(r["usage"], json!([]), "granted, none used");

    // the app uses one capability: an allowed check; a peek is only a look and records nothing
    let mut peek = app("check", "contacts.read");
    peek["peek"] = json!(true);
    assert_eq!(c.call(peek)["state"], "allowed");
    let before = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    assert_eq!(c.call(app("check", "files.read"))["state"], "allowed");
    let r = c.call(json!({"method": "review"}));
    let usage = r["usage"].as_array().unwrap();
    assert_eq!(usage.len(), 1, "only the used grant has a usage row: {r}");
    assert_eq!(usage[0]["what"], "files.read");
    assert_eq!(usage[0]["app_id"], "notes");
    assert!(usage[0]["at"].as_u64().unwrap() >= before, "with the time of the use");
    assert_eq!(r["grants"].as_array().unwrap().len(), 2, "the grants themselves are unchanged");

    // the log is a file beside the decisions, one row per grant
    let log = std::fs::read_to_string(p.join("state/usage.log")).unwrap();
    assert_eq!(log.lines().count(), 1, "{log}");
}
