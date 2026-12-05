//! BL2840-BL2844: the first-use prompt through the service's two doors. The host door's `first_use` waits for the person; the
//! trusted surface's `next` carries the prompt model, its `answer` carries the decision; the answer is recorded by the book.
#![cfg(feature = "service")]
mod signed_fixture;
use sankasi_permissions::consent::*;
use sankasi_permissions::service::{spawn, Config, PORTAL_SIGNER};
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

struct Rig {
    _d: tempfile::TempDir,
    host: std::path::PathBuf,
    surface: std::path::PathBuf,
}

fn rig() -> Rig {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().to_path_buf();
    std::env::set_var("SANKASI_TRUST_DIR", p.join("trust-does-not-exist"));
    std::env::set_var("SANKASI_TRUSTED_SIGNING_KEY", signed_fixture::testing::platform_key_hex());
    signed_fixture::testing::install(
        &p.join("packages"),
        &json!({"id": "cam", "name": "SnapCam", "permissions": ["camera.read", "microphone.read", "location.read", "files.read", "files.write", "screen.read"]}),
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
    Rig { _d: d, host, surface }
}

fn first_use(host: &Path, who: (&str, &str), session: &str, rest: Value) -> std::thread::JoinHandle<Value> {
    let host = host.to_path_buf();
    let mut v = json!({"method": "first_use", "signer": who.0, "app_id": who.1, "session": session});
    for (k, x) in rest.as_object().unwrap() {
        v[k] = x.clone();
    }
    std::thread::spawn(move || Conn::open(&host).call(v))
}

fn next_prompt(surf: &mut Conn) -> Value {
    surf.call(json!({"method": "next", "wait_ms": 10000}))["prompt"].clone()
}

#[test]
fn a_camera_prompt_is_drawn_from_the_model_answered_with_a_decision_and_remembered_for_the_session_only() {
    let r = rig();
    let mut surf = Conn::open(&r.surface);
    let who = (PLATFORM_SIGNER, "cam");
    let h = first_use(&r.host, who, "s1", json!({"kind": "camera", "purpose": "take your photo."}));
    let prompt = next_prompt(&mut surf);
    let m = &prompt["model"];
    assert_eq!(m["kind"], "camera");
    assert_eq!(m["title"], "SnapCam wants to use your camera");
    assert_eq!(m["body"], "This app needs camera access to take your photo.");
    assert_eq!(m["remember"], false);
    assert_eq!(m["remember_words"], "Remember for this session");
    // a wrong nonce is no answer
    let bad = surf.call(json!({"method": "answer", "id": prompt["id"], "nonce": "nope", "decision": {"allow": true, "remember": true}}));
    assert_eq!(bad["ok"], false);
    let ok = surf.call(json!({"method": "answer", "id": prompt["id"], "nonce": prompt["nonce"], "decision": {"allow": true, "remember": true}}));
    assert_eq!(ok["ok"], true, "{ok}");
    let a = h.join().unwrap();
    assert_eq!((a["state"].clone(), a["granted"]["kind"].clone()), (json!("allowed"), json!("plain")), "{a}");
    // the same session: allowed at once, no prompt
    let again = first_use(&r.host, who, "s1", json!({"kind": "camera"})).join().unwrap();
    assert_eq!(again["state"], "allowed");
    // F05: a new session asks again
    let h = first_use(&r.host, who, "s2", json!({"kind": "camera"}));
    let prompt = next_prompt(&mut surf);
    assert_eq!(prompt["model"]["kind"], "camera");
    let deny = surf.call(json!({"method": "answer", "id": prompt["id"], "nonce": prompt["nonce"], "decision": {"allow": false, "remember": false}}));
    assert_eq!(deny["ok"], true);
    assert_eq!(h.join().unwrap()["state"], "denied");
    // the denial is cached until revoked: no prompt, even in another session
    assert_eq!(first_use(&r.host, who, "s3", json!({"kind": "camera"})).join().unwrap()["state"], "denied");
    let mut host = Conn::open(&r.host);
    assert_eq!(host.call(json!({"method": "revoke_kind", "kind": "camera", "signer": who.0, "app_id": who.1}))["ok"], true);
    let h = first_use(&r.host, who, "s3", json!({"kind": "camera"}));
    assert_eq!(next_prompt(&mut surf)["model"]["kind"], "camera", "revoked: it asks again");
    drop(h);
}

#[test]
fn location_files_and_screen_prompts_take_their_options_and_never_a_wider_one_than_asked() {
    let r = rig();
    let mut surf = Conn::open(&r.surface);
    let who = (PLATFORM_SIGNER, "cam");
    // location: the app asks precise, the person gives approximate, always
    let h = first_use(&r.host, who, "s1", json!({"kind": "location", "granularity": "precise"}));
    let p = next_prompt(&mut surf);
    assert_eq!(p["model"]["choices"][0]["detail"], "Within 10 metres");
    let ok = surf.call(json!({"method": "answer", "id": p["id"], "nonce": p["nonce"], "decision": {"allow": true, "choice": "approximate", "always": true}}));
    assert_eq!(ok["ok"], true, "{ok}");
    let a = h.join().unwrap();
    assert_eq!((a["granted"]["kind"].clone(), a["granted"]["granularity"].clone()), (json!("location"), json!("approximate")), "{a}");
    // files: read only on Pictures is remembered across sessions; the app that asked to write is asked again for the write
    let h = first_use(&r.host, who, "s1", json!({"kind": "files", "scope": "pictures", "mode": "read_write"}));
    let p = next_prompt(&mut surf);
    assert_eq!(p["model"]["title"], "SnapCam wants to access your Pictures folder");
    assert_eq!(p["model"]["remember"], true, "a folder: Remember starts checked");
    assert_eq!(p["model"]["path_preview"], "~/Pictures");
    let ok = surf.call(json!({"method": "answer", "id": p["id"], "nonce": p["nonce"], "decision": {"allow": true, "choice": "read_only", "remember": true}}));
    assert_eq!(ok["ok"], true, "{ok}");
    let given = h.join().unwrap();
    assert_eq!(given["state"], "denied", "read-only was given, the write the app asked for was not: {given}");
    assert!(given["reason"].as_str().unwrap().contains("less than"), "{given}");
    let read = first_use(&r.host, who, "s2", json!({"kind": "files", "scope": "pictures", "mode": "read_only"})).join().unwrap();
    assert_eq!((read["state"].clone(), read["granted"]["mode"].clone()), (json!("allowed"), json!("read_only")), "{read}");
    // screen, for an app that reaches the desktop through the portal: known by its id, still asked
    let h = first_use(&r.host, (PORTAL_SIGNER, "org.mozilla.firefox"), "s1", json!({"kind": "screen", "target": "window"}));
    let p = next_prompt(&mut surf);
    assert_eq!(p["model"]["title"], "Firefox wants to record your screen");
    // asked for one window, the person may not give the entire screen
    let bad = surf.call(json!({"method": "answer", "id": p["id"], "nonce": p["nonce"], "decision": {"allow": true, "choice": "entire"}}));
    assert_eq!(bad["ok"], false, "wider than asked: {bad}");
    drop(h);
}
