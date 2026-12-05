//! BL2840-BL2844: Settings' revoke by kind, through the service's host door: a granted camera is taken back and the next check is
//! undecided again; an unknown kind is refused.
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
fn settings_revokes_a_kind_through_the_host_door_and_the_next_check_is_undecided() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    std::env::set_var("SANKASI_TRUST_DIR", p.join("trust-does-not-exist"));
    std::env::set_var("SANKASI_TRUSTED_SIGNING_KEY", signed_fixture::testing::platform_key_hex());
    signed_fixture::testing::install(&p.join("packages"), &json!({"id": "cam", "name": "Cam", "permissions": ["camera.read", "location.read"]}), &[]);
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
    let app = |m: &str, what: &str| json!({"method": m, "signer": PLATFORM_SIGNER, "app_id": "cam", "what": what, "session": "s1"});
    // the person allows the camera at the trusted surface
    let mut surf = Conn::open(&surface);
    let h = host.clone();
    let req = app("ask", "camera.read");
    let asker = std::thread::spawn(move || Conn::open(&h).call(req));
    let prompt = surf.call(json!({"method": "next", "wait_ms": 10000}))["prompt"].clone();
    assert_eq!(surf.call(json!({"method": "answer", "id": prompt["id"], "nonce": prompt["nonce"], "allow": true}))["ok"], true);
    assert_eq!(asker.join().unwrap()["state"], "allowed");
    let mut c = Conn::open(&host);
    assert_eq!(c.call(app("check", "camera.read"))["state"], "allowed");
    // Settings > Privacy: take the camera back
    let r = c.call(json!({"method": "revoke_kind", "kind": "camera", "signer": PLATFORM_SIGNER, "app_id": "cam"}));
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(c.call(app("check", "camera.read"))["state"], "unset", "undecided again: the next use asks");
    let r = c.call(json!({"method": "revoke_kind", "kind": "toaster", "signer": PLATFORM_SIGNER, "app_id": "cam"}));
    assert_eq!(r["ok"], false);
    // the Privacy list covers the kind too
    let r = c.call(json!({"method": "permissions"}));
    assert_eq!(r["ok"], true);
}
