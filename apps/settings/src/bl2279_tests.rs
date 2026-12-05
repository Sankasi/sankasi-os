//! BL2279: the Privacy pane against the real Permission Broker: a camera grant the person gives at the trusted surface is listed with the
//! date of its last use (from the broker's usage log), Reset all in the pane withdraws it, and the next request by the same app is a
//! prompt again rather than an answer.
use crate::consent_review as cr;
use crate::panels::hits::Act;
use crate::pane_clicks::{click, open, redraw};
use sankasi_permissions::consent::PLATFORM_SIGNER;
use sankasi_permissions::service::{spawn, Config};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;

#[path = "../../../crates/permissions/tests/signed_fixture/mod.rs"]
mod signed_fixture;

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

fn request(method: &str, what: &str) -> Value {
    json!({"method": method, "signer": PLATFORM_SIGNER, "app_id": "recorder", "what": what, "session": "s1"})
}

#[test]
fn bl2279_a_camera_grant_is_listed_with_its_last_use_and_reset_makes_the_next_request_prompt() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    crate::tenv::set_process_var("SANKASI_TRUST_DIR", p.join("trust-does-not-exist"));
    crate::tenv::set_process_var("SANKASI_TRUSTED_SIGNING_KEY", signed_fixture::testing::platform_key_hex());
    signed_fixture::testing::install(&p.join("packages"), &json!({"id": "recorder", "name": "Recorder", "permissions": ["camera.read"]}), &[]);
    // SAFETY: getegid has no failure mode and touches no memory
    let gid = unsafe { libc::getegid() };
    let c = Config { socket: p.join("run/permissions.sock"), surface_socket: p.join("run/surface.sock"), state_dir: p.join("state"), packages_dir: p.join("packages"), apps_dir: p.join("apps"), surface_gid: gid };
    let (host, surface) = (c.socket.clone(), c.surface_socket.clone());
    spawn(c).unwrap();
    crate::tenv::set_var("SANKASI_PERMISSIONS_SOCKET", &host);

    // the person grants the camera at the trusted surface
    let mut surf = Conn::open(&surface);
    let h = host.clone();
    let asker = std::thread::spawn(move || Conn::open(&h).call(request("ask", "camera.read")));
    let prompt = surf.call(json!({"method": "next", "wait_ms": 10000}))["prompt"].clone();
    assert_eq!(surf.call(json!({"method": "answer", "id": prompt["id"], "nonce": prompt["nonce"], "allow": true}))["ok"], true);
    assert_eq!(asker.join().unwrap()["state"], "allowed");

    // the pane lists the grant; before any use there is no last-used date
    let mut s = open("Privacy & Security");
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64;
    cr::set_now_for_test(Some(now));
    let rows = cr::current().capability_rows(now);
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0].name, "Recorder");
    assert_eq!(rows[0].last_used, None, "granted but never used");

    // the app uses the camera: the broker's usage log gives the pane a date
    let mut app = Conn::open(&host);
    assert_eq!(app.call(request("check", "camera.read"))["state"], "allowed");
    cr::refresh();
    let rows = cr::current().capability_rows(now);
    assert!(rows[0].last_used.is_some(), "the use is dated: {rows:?}");
    assert!(std::fs::read_to_string(p.join("state/usage.log")).unwrap().lines().count() >= 1, "from the real usage log");

    // Reset all in the pane withdraws the grant: the same request no longer answers, it is unset and asking prompts again
    redraw(&s);
    assert!(click(&mut s, &Act::ResetPermissions));
    assert_eq!(Conn::open(&host).call(request("check", "camera.read"))["state"], "unset");
    let h = host.clone();
    let asker = std::thread::spawn(move || Conn::open(&h).call(request("ask", "camera.read")));
    let again = surf.call(json!({"method": "next", "wait_ms": 10000}));
    assert!(again["prompt"]["id"].is_number() || again["prompt"]["id"].is_string(), "the next use prompts again: {again}");
    // the person says no this time; the app is told
    let pr = again["prompt"].clone();
    surf.call(json!({"method": "answer", "id": pr["id"], "nonce": pr["nonce"], "allow": false}));
    assert_ne!(asker.join().unwrap()["state"], "allowed");

    cr::set_now_for_test(None);
    crate::tenv::remove_process_var("SANKASI_TRUST_DIR");
    crate::tenv::remove_process_var("SANKASI_TRUSTED_SIGNING_KEY");
    crate::tenv::remove_var("SANKASI_PERMISSIONS_SOCKET");
}
