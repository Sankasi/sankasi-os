//! BL1833: Privacy lists camera, microphone, location and screen with the installed apps that could use each, a grant toggle
//! per app backed by the broker's decision store, and Reset all. Revocation applies on the next request.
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

fn state_of(devices: &Value, object: &str, app: &str) -> String {
    let d = devices.as_array().unwrap().iter().find(|d| d["object"] == object).unwrap_or_else(|| panic!("{object} listed"));
    d["apps"].as_array().unwrap().iter().find(|a| a["app_id"] == app).map(|a| a["state"].as_str().unwrap().to_string()).unwrap_or_else(|| "not listed".into())
}

#[test]
fn bl1833_grant_then_revoke_microphone_for_a_fixture_app_is_denied_on_the_next_request_and_the_store_file_changes() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    std::env::set_var("SANKASI_TRUST_DIR", p.join("trust-does-not-exist"));
    std::env::set_var("SANKASI_TRUSTED_SIGNING_KEY", signed_fixture::testing::platform_key_hex());
    signed_fixture::testing::install(&p.join("packages"), &json!({"id": "recorder", "name": "Recorder", "permissions": ["microphone.read", "files.read"]}), &[]);
    signed_fixture::testing::install(&p.join("packages"), &json!({"id": "notes", "name": "Notes", "permissions": ["files.read"]}), &[]);
    let c = Config {
        socket: p.join("run/permissions.sock"),
        surface_socket: p.join("run/surface.sock"),
        state_dir: p.join("state"),
        packages_dir: p.join("packages"),
        apps_dir: p.join("apps"),
        surface_gid: my_group(),
    };
    let host = c.socket.clone();
    let store = c.state_dir.join("decisions.log");
    spawn(c).unwrap();
    let mut h = Conn::open(&host);
    let app = |m: &str, what: &str| json!({"method": m, "signer": PLATFORM_SIGNER, "app_id": "recorder", "what": what, "session": "s1"});

    // the list names the app under microphone (its manifest asks for it) and not under the others; Notes asks for none
    let r = h.call(json!({"method": "permissions"}));
    assert_eq!(r["ok"], true, "{r}");
    let devices = &r["devices"];
    let objects: Vec<&str> = devices.as_array().unwrap().iter().map(|d| d["object"].as_str().unwrap()).collect();
    assert_eq!(objects, ["camera", "microphone", "location", "screen"]);
    assert_eq!(state_of(devices, "microphone", "recorder"), "unset");
    assert_eq!(state_of(devices, "camera", "recorder"), "not listed");
    assert_eq!(state_of(devices, "microphone", "notes"), "not listed");

    // the person turns it on in Settings: the next request is allowed
    let before = std::fs::metadata(&store).map(|m| m.len()).unwrap_or(0);
    let mut g = app("grant", "microphone.read");
    g["how_long"] = json!({"kind": "until_revoked"});
    assert_eq!(h.call(g)["ok"], true);
    assert_eq!(h.call(app("check", "microphone.read"))["state"], "allowed");
    assert_eq!(state_of(&h.call(json!({"method": "permissions"}))["devices"], "microphone", "recorder"), "allowed");
    let granted = std::fs::metadata(&store).unwrap().len();
    assert!(granted > before, "the permission store file recorded the grant");

    // and off again: denied on the next request, and the store grew by the signed record
    let r = h.call(app("deny", "microphone.read"));
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(h.call(app("check", "microphone.read"))["state"], "denied", "revocation applies on the next request");
    assert_eq!(state_of(&h.call(json!({"method": "permissions"}))["devices"], "microphone", "recorder"), "denied");
    assert!(std::fs::metadata(&store).unwrap().len() > granted, "the permission store file recorded the revoke");

    // Reset all: the decisions are withdrawn, the app is back to asking
    assert_eq!(h.call(app("revoke", "microphone.read"))["ok"], true);
    assert_eq!(state_of(&h.call(json!({"method": "permissions"}))["devices"], "microphone", "recorder"), "unset");
    assert_eq!(h.call(app("check", "microphone.read"))["state"], "unset");

    // Settings may not turn on what the manifest never asked for, nor anything but the four devices
    let mut bad = app("grant", "camera.read");
    bad["how_long"] = json!({"kind": "until_revoked"});
    assert_eq!(h.call(bad)["ok"], false, "camera is not in the Recorder manifest");
    let mut bad = app("grant", "files.read");
    bad["how_long"] = json!({"kind": "until_revoked"});
    assert_eq!(h.call(bad)["ok"], false, "files are not a live device");
    let mut bad = json!({"method": "grant", "signer": PLATFORM_SIGNER, "app_id": "notes", "what": "microphone.read"});
    bad["how_long"] = json!({"kind": "until_revoked"});
    assert_eq!(h.call(bad)["ok"], false, "Notes is not entitled to the microphone");
}
