//! BL1590 (settings-host.md 9.1): the consent review panes read the broker's capability list and the per-item overrides
//! other surfaces minted; reversing an override removes it from the broker's store; the Settings host holds neither.
#![cfg(feature = "service")]
mod signed_fixture;
use sankasi_permissions::consent::*;
use sankasi_permissions::service::{spawn, Config};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};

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

fn what(rows: &Value) -> Vec<String> {
    rows.as_array().unwrap().iter().map(|r| r["what"].as_str().unwrap().to_string()).collect()
}

#[test]
fn bl1590_review_lists_grants_and_overrides_and_reversing_an_override_clears_it_from_the_store() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    std::env::set_var("SANKASI_TRUST_DIR", p.join("trust-does-not-exist"));
    std::env::set_var("SANKASI_TRUSTED_SIGNING_KEY", signed_fixture::testing::platform_key_hex());
    signed_fixture::testing::install(
        &p.join("packages"),
        &json!({"id": "notes", "name": "Notes", "permissions": ["files.read"]}),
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
    let (host, surface): (PathBuf, PathBuf) = (c.socket.clone(), c.surface_socket.clone());
    spawn(c).unwrap();
    let app = |m: &str, what: &str| {
        json!({"method": m, "signer": PLATFORM_SIGNER, "app_id": "notes", "what": what, "session": "s1"})
    };

    // 1. a capability granted by the person at the trusted surface
    let mut surf = Conn::open(&surface);
    let h = host.clone();
    let req = app("ask", "files.read");
    let asker = std::thread::spawn(move || Conn::open(&h).call(req));
    let prompt = surf.call(json!({"method": "next", "wait_ms": 10000}))["prompt"].clone();
    assert_eq!(surf.call(json!({"method": "answer", "id": prompt["id"], "nonce": prompt["nonce"], "allow": true}))["ok"], true);
    assert_eq!(asker.join().unwrap()["state"], "allowed");

    // 2. a per-item launch override minted by another surface (the file browser's choice of one item)
    let mut c = Conn::open(&host);
    let mut g = app("gesture", "files.habc.read");
    g["by"] = json!("open-with");
    g["how_long"] = json!({"kind": "until_revoked"});
    let r = c.call(g);
    assert_eq!(r["ok"], true, "{r}");

    // both appear, in their own list
    let r = c.call(json!({"method": "review"}));
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(what(&r["grants"]), ["files.read"]);
    assert_eq!(what(&r["overrides"]), ["files.habc.read"]);
    assert_eq!(r["grants"][0]["name"], "Notes", "the list names the app from its verified install");

    // reversing the override removes it from the broker store, and only it
    let r = c.call(app("revoke", "files.habc.read"));
    assert_eq!(r["ok"], true, "{r}");
    let r = c.call(json!({"method": "review"}));
    assert_eq!(what(&r["overrides"]), Vec::<String>::new());
    assert_eq!(what(&r["grants"]), ["files.read"], "the capability grant is untouched");
    let list = c.call(json!({"method": "list"}));
    assert!(!what(&list["decisions"]).iter().any(|w| w.starts_with("files.h")), "{list}");

    // the Settings host holds neither: no decision names it, and it is refused both
    for w in ["files.read", "files.habc.read"] {
        let mut q = app("check", w);
        q["app_id"] = json!("settings");
        assert_ne!(c.call(q)["state"], "allowed", "{w}");
    }
    let all = c.call(json!({"method": "review"}));
    for row in all["grants"].as_array().unwrap().iter().chain(all["overrides"].as_array().unwrap()) {
        assert_ne!(row["app_id"], "settings");
    }
}
